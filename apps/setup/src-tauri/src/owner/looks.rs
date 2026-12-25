//! Recording a value's region for its looks: starting it, and what the UI
//! shows of it. Each frame reaches it through `Owner::record`, and stopping
//! and discarding are those of any recording, in `recording.rs`.

use std::time::Instant;

use crate::recording::Recorder;
use crate::recording::looks::{LookRecording, LookRecordingView};
use appytappy_config::app_file::RegionDef;

use super::Owner;
use super::host::Host;

impl<H: Host> Owner<H> {
    /// Records `region` of the picked window, drawn on `screenshot`,
    /// keeping a screenshot each time it shows a look that no screenshot of
    /// that window size shows yet, within `tolerance`. Starts a new
    /// recording in place of any recording, and answers its number.
    pub(crate) fn start_look_recording(
        &mut self,
        region: RegionDef,
        tolerance: u8,
        screenshot: usize,
    ) -> Result<u64, String> {
        let (region, window_size) = self.recordable(region, screenshot)?;
        let id = self.tickets.next();
        let recording = LookRecording::new(
            id,
            region,
            tolerance,
            window_size,
            self.capture.screenshots(),
            Instant::now(),
        );
        self.record_with(Recorder::Looks(recording));
        self.record_newest();
        Ok(id.number())
    }

    /// The recording of looks as the interface shows it, or `None` without
    /// one. A frame that came while the recording rested is compared once
    /// it no longer does.
    pub(crate) fn look_recording_state(&mut self) -> Option<LookRecordingView> {
        let now = self.host.now();
        if let Some(Recorder::Looks(recording)) = self.capture.recording()
            && recording.owes_comparison(now)
        {
            self.record_newest();
        }
        match self.capture.recording() {
            Some(Recorder::Looks(recording)) => Some(recording.view(Instant::now())),
            Some(Recorder::Readings(_)) | None => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::time::Duration;

    use appytappy_sources::screen::{FrameHandler, Image, Size};

    use crate::owner::PREVIEW_INTERVAL;
    use crate::owner::test_support::{
        FakeHost, Harness, capturing, characters_in, frame_image, harness,
    };
    use crate::pixels;

    use crate::recording::looks::MAX_LOOKS;

    use super::*;

    /// A `width` by 2 frame whose every pixel has `shade` for its red,
    /// green, and blue.
    fn shade_of(width: u32, shade: u8) -> Image {
        let pixels = usize::try_from(width)
            .expect("a small frame")
            .checked_mul(2)
            .expect("a small frame");
        Image::new(
            Size { width, height: 2 },
            [shade, shade, shade, 0].repeat(pixels),
        )
        .expect("matching length")
    }

    /// A 4 by 2 frame of `shade`, the size of [`frame_image`].
    fn shade(shade: u8) -> Image {
        shade_of(4, shade)
    }

    /// Records the looks of the whole 4 by 2 frame, drawn on screenshot 0,
    /// where shades at most 10 apart are one look.
    fn start_looks(owner: &mut Owner<FakeHost>) -> Result<u64, String> {
        let region: RegionDef =
            serde_json::from_str(r#"{"x":0,"y":0,"width":4,"height":2}"#).expect("valid JSON");
        owner.start_look_recording(region, 10, 0)
    }

    impl Harness {
        /// The recording of looks as the UI sees it.
        fn looks(&mut self) -> Option<LookRecordingView> {
            self.ask(Owner::look_recording_state)
        }

        /// The screenshots the recording of looks kept.
        fn kept(&mut self) -> Vec<usize> {
            self.looks().expect("a recording of looks").kept
        }

        /// A harness that picked the window and took [`frame_image`] as
        /// screenshot 0, with the capture's handler.
        fn with_screenshot() -> (Self, FrameHandler) {
            let mut harness = harness(false);
            let mut handler = harness.pick();
            harness.deliver(&mut handler, Ok(&frame_image()));
            assert_eq!(harness.ask(Owner::screenshot), Ok(0));
            (harness, handler)
        }
    }

    #[test]
    fn a_recording_keeps_a_screenshot_of_each_look_once() {
        let (mut harness, mut handler) = Harness::with_screenshot();
        assert_eq!(harness.looks(), None);
        harness.ask(start_looks).expect("records");
        let started = harness.looks().expect("it records");
        assert!(started.recording);
        assert_eq!(started.kept, Vec::<usize>::new());
        assert_eq!(started.problem, None);
        // The looks at shades 100 and 150; 105 and 110 are within 10 of the
        // first, and the first comes back after the second.
        for frame in [
            frame_image(),
            shade(100),
            shade(105),
            shade(110),
            shade(150),
            shade(100),
            shade(160),
        ] {
            harness.deliver(&mut handler, Ok(&frame));
        }
        assert_eq!(
            harness.kept(),
            [1, 2],
            "the look of screenshot 0 is known, and each new look is kept once"
        );
        let pixels_of =
            |index| move |owner: &mut Owner<FakeHost>| owner.screenshot_pixels(index, 4);
        assert_eq!(
            harness.ask(pixels_of(1)),
            Some(pixels::rgba(&shade(100), 4)),
            "the frame that first showed the look"
        );
        assert_eq!(
            harness.ask(pixels_of(2)),
            Some(pixels::rgba(&shade(150), 4))
        );
        assert_eq!(harness.ask(pixels_of(3)), None);
        assert_eq!(
            harness.ask(Owner::screenshot),
            Ok(3),
            "a screenshot the user takes follows the recorded ones"
        );

        harness.stop_recording();
        harness.deliver(&mut handler, Ok(&shade(200)));
        let stopped = harness.looks().expect("it stays to say what it kept");
        assert!(!stopped.recording);
        assert_eq!(stopped.kept, [1, 2], "a stopped recording keeps no more");
        assert_eq!(stopped.problem, None);
        assert_eq!(stopped.id, started.id);
    }

    #[test]
    fn recording_again_keeps_only_looks_no_screenshot_shows() {
        let (mut harness, mut handler) = Harness::with_screenshot();
        // A screenshot of another window size shows other pixels in the
        // region, so its look is not known.
        harness.deliver(&mut handler, Ok(&shade_of(5, 60)));
        assert_eq!(harness.ask(Owner::screenshot), Ok(1));
        harness.ask(start_looks).expect("records");
        harness.deliver(&mut handler, Ok(&shade(100)));
        harness.stop_recording();
        assert_eq!(harness.kept(), [2]);

        harness.ask(start_looks).expect("records again");
        let again = harness.looks().expect("a new recording");
        assert!(again.recording);
        assert_eq!(again.kept, Vec::<usize>::new());
        for frame in [shade(100), frame_image(), shade(60)] {
            harness.deliver(&mut handler, Ok(&frame));
        }
        assert_eq!(
            harness.kept(),
            [3],
            "only the look no screenshot of this window size shows"
        );
        harness.stop_recording();
        // A removed screenshot's look is not known any more.
        assert_eq!(harness.ask(|owner| owner.remove_screenshots(&[2])), Ok(()));
        harness.ask(start_looks).expect("records once more");
        harness.deliver(&mut handler, Ok(&shade(100)));
        assert_eq!(harness.kept(), [4]);
    }

    #[test]
    fn a_recording_keeps_the_look_a_still_window_shows_as_it_starts() {
        let (mut harness, mut handler) = Harness::with_screenshot();
        harness.deliver(&mut handler, Ok(&shade(100)));
        harness.ask(start_looks).expect("records");
        assert_eq!(harness.kept(), [1]);
        harness.deliver(&mut handler, Ok(&shade(100)));
        assert_eq!(harness.kept(), [1], "the look is known since");
    }

    #[test]
    fn a_recording_stops_once_it_kept_as_many_screenshots_as_it_may() {
        let (mut harness, mut handler) = Harness::with_screenshot();
        harness.ask(start_looks).expect("records");
        // Shades 15 apart are each a new look.
        let look = |index: usize| {
            let index = u8::try_from(index).expect("few looks");
            shade(index.checked_mul(15).expect("a shade"))
        };
        let last = MAX_LOOKS.checked_sub(1).expect("at least one look");
        for index in 0..last {
            harness.deliver(&mut handler, Ok(&look(index)));
        }
        let room = harness.looks().expect("it records");
        assert!(room.recording, "one more fits");
        assert_eq!(room.problem, None);
        for index in [last, MAX_LOOKS] {
            harness.deliver(&mut handler, Ok(&look(index)));
        }
        let full = harness.looks().expect("it stays to say why");
        assert!(!full.recording);
        assert_eq!(
            full.kept.len(),
            MAX_LOOKS,
            "the look after the last is not kept"
        );
        assert_eq!(
            full.problem.as_deref(),
            Some(
                "Recording stopped: it kept 16 screenshots, as many as one recording keeps. \
                 Remove the ones you do not need, then start recording again to keep more."
            )
        );
        // Starting again keeps more, as a new recording.
        harness.ask(start_looks).expect("records again");
        let again = harness.looks().expect("a new recording");
        assert!(again.recording);
        assert_eq!(again.problem, None);
        assert_ne!(again.id, full.id);
    }

    #[test]
    fn a_frame_that_took_long_makes_the_recording_rest_and_compare_none_meanwhile() {
        let (mut harness, mut handler) = Harness::with_screenshot();
        harness.ask(start_looks).expect("records");
        // The owner gets to this frame ten seconds after it arrived, so the
        // recording rests four times that, until fifty seconds in.
        let slow = shade(100);
        let message = harness.sent(&mut handler, Ok((slow.size(), &slow)), PREVIEW_INTERVAL);
        harness.wait(Duration::from_secs(10));
        assert!(harness.owner.handle(message).is_continue());
        assert_eq!(harness.kept(), [1]);
        harness.wait(Duration::from_secs(39));
        harness.deliver(&mut handler, Ok(&shade(150)));
        assert_eq!(
            harness.kept(),
            [1],
            "a frame that comes while it rests is not compared"
        );
        assert_eq!(
            harness.ask(|owner| owner.preview(4)),
            Ok(Some(pixels::rgba(&shade(150), 4))),
            "the frame still shows in the preview"
        );
        harness.wait(Duration::from_secs(1));
        assert_eq!(
            harness.kept(),
            [1, 2],
            "a still window's frame is compared once it rested"
        );
    }

    #[test]
    fn no_screenshot_is_removed_while_looks_are_recorded() {
        let (mut harness, mut handler, root) = capturing("looks-no-removal");
        harness.ask(start_looks).expect("records");
        harness.deliver(&mut handler, Ok(&shade(100)));
        assert_eq!(
            harness.ask(|owner| owner.remove_screenshots(&[1])),
            Err("Stop recording to remove a screenshot.".to_owned())
        );
        assert!(
            harness.ask(|owner| owner.screenshot_pixels(1, 4)).is_some(),
            "the refused removal released nothing"
        );
        harness.deliver(&mut handler, Ok(&shade(100)));
        assert_eq!(harness.kept(), [1], "so the look it kept is still known");
        harness.stop_recording();
        assert_eq!(harness.ask(|owner| owner.remove_screenshots(&[1])), Ok(()));
        assert_eq!(harness.ask(|owner| owner.screenshot_pixels(1, 4)), None);

        // A recording of readings holds no look, so it refuses nothing.
        let whole: RegionDef =
            serde_json::from_str(r#"{"x":0,"y":0,"width":4,"height":2}"#).expect("valid JSON");
        harness
            .ask(|owner| owner.start_recording(characters_in(whole), false))
            .expect("records readings");
        assert_eq!(harness.ask(|owner| owner.remove_screenshots(&[7])), Ok(()));
        std::fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn a_capture_failure_stops_the_recording_and_says_why() {
        let (mut harness, mut handler) = Harness::with_screenshot();
        harness.ask(start_looks).expect("records");
        harness.deliver(&mut handler, Ok(&shade(100)));
        harness.deliver(&mut handler, Err(io::Error::other("a frame was lost")));
        let stopped = harness.looks().expect("it stays to say why");
        assert!(!stopped.recording, "nothing records while frames fail");
        assert_eq!(
            stopped.problem.as_deref(),
            Some(
                "Recording stopped: A frame was lost. Start recording again once the window shows."
            )
        );
        assert_eq!(stopped.kept, [1], "what it kept stays");
        harness.deliver(&mut handler, Ok(&shade(150)));
        assert_eq!(
            harness.kept(),
            [1],
            "frames that come again do not restart it"
        );
        harness.ask(start_looks).expect("records again");
        harness.deliver(&mut handler, Ok(&shade(150)));
        let going = harness.looks().expect("a new recording");
        assert!(going.recording);
        assert_eq!(going.problem, None);
        assert_eq!(going.kept, [2]);
    }

    #[test]
    fn a_closed_window_ends_the_recording_and_no_other_starts() {
        let (mut harness, mut handler) = Harness::with_screenshot();
        assert_eq!(
            harness.ask(|owner| {
                let region: RegionDef =
                    serde_json::from_str(r#"{"x":0,"y":0,"width":4,"height":2}"#)
                        .expect("valid JSON");
                owner.start_look_recording(region, 10, 1)
            }),
            Err("Take a screenshot first.".to_owned()),
            "the region is drawn on a screenshot"
        );
        assert_eq!(harness.looks(), None);
        harness.ask(start_looks).expect("records");
        harness.deliver(&mut handler, Ok(&shade(100)));
        harness.stop_recording();
        harness.deliver(
            &mut handler,
            Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "the captured window closed",
            )),
        );
        let ended = harness.looks().expect("it stays to say why");
        assert!(!ended.recording);
        assert_eq!(
            ended.problem.as_deref(),
            Some("Recording stopped: The captured window closed."),
            "a recording the user stopped says so too, since no other can start"
        );
        assert_eq!(
            harness.ask(start_looks),
            Err("The captured window closed.".to_owned())
        );
        assert_eq!(harness.kept(), [1], "the refused start left it as it was");
    }

    #[test]
    fn discarding_keeps_its_screenshots_and_leaving_the_window_drops_them_too() {
        let (mut harness, mut handler) = Harness::with_screenshot();
        harness.ask(start_looks).expect("records");
        harness.deliver(&mut handler, Ok(&shade(100)));
        harness.ask(Owner::discard_recording);
        assert_eq!(harness.looks(), None);
        assert!(
            harness.ask(|owner| owner.screenshot_pixels(1, 4)).is_some(),
            "the screenshots it kept stay"
        );
        harness.deliver(&mut handler, Ok(&shade(150)));
        assert_eq!(harness.looks(), None, "nothing records without a recording");

        harness.ask(start_looks).expect("records");
        let mut next = harness.pick();
        assert_eq!(harness.looks(), None, "another window drops it");
        assert_eq!(harness.ask(|owner| owner.screenshot_pixels(1, 4)), None);
        harness.deliver(&mut next, Ok(&frame_image()));
        assert_eq!(harness.ask(Owner::screenshot), Ok(0));
        harness.ask(start_looks).expect("records");
        harness.ask(Owner::stop);
        assert_eq!(harness.looks(), None, "leaving the flow drops it");
    }
}
