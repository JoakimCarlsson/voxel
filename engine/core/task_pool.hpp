#pragma once

#include <algorithm>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <thread>
#include <type_traits>
#include <vector>

namespace voxel {

class TaskPool final {
  public:
    explicit TaskPool(std::uint32_t thread_count);
    ~TaskPool();

    TaskPool(const TaskPool&) = delete;
    TaskPool& operator=(const TaskPool&) = delete;
    TaskPool(TaskPool&&) = delete;
    TaskPool& operator=(TaskPool&&) = delete;

    [[nodiscard]] std::uint32_t thread_count() const noexcept {
        return static_cast<std::uint32_t>(workers_.size()) + 1U;
    }

    template <class Fn> void run(Fn&& fn) {
        dispatch(
            [](void* data, std::uint32_t worker) {
                (*static_cast<std::remove_reference_t<Fn>*>(data))(worker);
            },
            &fn);
    }

    template <class Fn>
    void parallel_for(std::size_t count, std::size_t grain, Fn&& fn) {
        if (count == 0) {
            return;
        }
        const std::size_t blocks = (count + grain - 1) / grain;
        if (blocks <= 1 || workers_.empty()) {
            fn(std::size_t{0}, count);
            return;
        }
        std::atomic<std::size_t> next{0};
        run([&](std::uint32_t) {
            for (;;) {
                const std::size_t block =
                    next.fetch_add(1, std::memory_order_relaxed);
                if (block >= blocks) {
                    return;
                }
                const std::size_t begin = block * grain;
                fn(begin, std::min(count, begin + grain));
            }
        });
    }

    static void relax() noexcept;

  private:
    using Call = void (*)(void*, std::uint32_t);

    void dispatch(Call call, void* data);
    void worker_loop(std::uint32_t index);

    std::vector<std::thread> workers_;
    std::atomic<std::uint32_t> epoch_{0};
    std::atomic<std::uint32_t> finished_{0};
    std::atomic<bool> stopping_{false};
    Call call_{};
    void* data_{};
};

} // namespace voxel
