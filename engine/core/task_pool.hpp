#pragma once

#include <algorithm>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <thread>
#include <type_traits>
#include <vector>

namespace voxel {

/** A fixed set of spinning worker threads that run one job at a time. */
class TaskPool final {
  public:
    /**
     * @brief Starts the workers.
     * @param thread_count Total threads including the caller; workers start for
     * counts above one.
     */
    explicit TaskPool(std::uint32_t thread_count);
    /** @brief Stops and joins every worker. */
    ~TaskPool();

    TaskPool(const TaskPool&) = delete;
    TaskPool& operator=(const TaskPool&) = delete;
    TaskPool(TaskPool&&) = delete;
    TaskPool& operator=(TaskPool&&) = delete;

    /**
     * @brief Counts the threads that take part in a job.
     * @return Workers plus the calling thread.
     */
    [[nodiscard]] std::uint32_t thread_count() const noexcept {
        return static_cast<std::uint32_t>(workers_.size()) + 1U;
    }

    /**
     * @brief Runs a callable once on every thread and waits for all to finish.
     * @param fn Callable taking the worker index; the caller is index zero.
     */
    template <class Fn> void run(Fn&& fn) {
        dispatch(
            [](void* data, std::uint32_t worker) {
                (*static_cast<std::remove_reference_t<Fn>*>(data))(worker);
            },
            &fn);
    }

    /**
     * @brief Splits a range into blocks that threads claim dynamically.
     * @param count Number of items.
     * @param grain Items per block; must be nonzero.
     * @param fn Callable taking a half-open range as begin and end indices.
     *
     * Runs inline as a single call when there is at most one block or no
     * workers.
     */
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

    /** @brief Hints to the processor that the caller is spin-waiting. */
    static void relax() noexcept;

  private:
    /** Type-erased job entry point taking the job data and worker index. */
    using Call = void (*)(void*, std::uint32_t);

    /**
     * @brief Wakes the workers, runs the job on the caller too and waits.
     * @param call Job entry point.
     * @param data Opaque pointer passed to the entry point.
     */
    void dispatch(Call call, void* data);
    /**
     * @brief Waits for each job epoch and runs it until the pool stops.
     * @param index Worker index, starting at one.
     */
    void worker_loop(std::uint32_t index);

    std::vector<std::thread> workers_;
    std::atomic<std::uint32_t> epoch_{0};
    std::atomic<std::uint32_t> finished_{0};
    std::atomic<bool> stopping_{false};
    Call call_{};
    void* data_{};
};

} // namespace voxel
