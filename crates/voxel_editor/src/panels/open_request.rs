//! Requests the project panel makes of editors that live in other panels.

use std::cell::RefCell;

/// Something the project panel asks another panel to do with an asset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenRequest {
    /// Open an animation clip in the animation panel.
    Animation(String),
    /// Open a particle effect in the particle effect panel.
    Particles(String),
    /// Open an audio resource in the audio resource editor.
    AudioResource(String),
    /// Play an audio file or resource in the preview mixer.
    PreviewAudio(String),
}

thread_local! {
    /// The requests nobody has taken yet, oldest first.
    static PENDING: RefCell<Vec<OpenRequest>> = const { RefCell::new(Vec::new()) };
}

/// Queues a request.
pub fn request(open: OpenRequest) {
    PENDING.with(|pending| pending.borrow_mut().push(open));
}

/// Takes every queued request, oldest first.
pub fn take_requests() -> Vec<OpenRequest> {
    PENDING.with(|pending| std::mem::take(&mut *pending.borrow_mut()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::editor_state;

    /// A clip request from the Project panel reaches the animation panel and
    /// leaves the requests of other panels queued.
    #[test]
    fn animation_requests_are_served_and_others_kept() {
        let mut state = editor_state();
        let _ = take_requests();
        request(OpenRequest::Animation("anims/swing.anim".to_owned()));
        request(OpenRequest::Particles("fx/spark.particles".to_owned()));
        crate::subsystems::animation::panel::tick(&mut state);
        assert_eq!(state.animation.request.requested(), "");
        assert_eq!(
            take_requests(),
            vec![OpenRequest::Particles("fx/spark.particles".to_owned())]
        );
    }
}
