//! Android-only post-mix gate. Rodio does not expose the device's CPAL stream.
//! Keep the device source alive through silence; freeze at whole-frame boundaries.
use rodio::{
    ChannelCount, SampleRate, Source,
    mixer::{Mixer, MixerSource, mixer},
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Duration,
};

#[derive(Clone, Default)]
pub(super) struct Suspension(Arc<AtomicBool>);

impl Suspension {
    pub(super) fn set(&self, value: bool) {
        self.0.store(value, Relaxed);
    }

    pub(super) fn attach(&self, device: &Mixer, channels: ChannelCount, rate: SampleRate) -> Mixer {
        let (input, source) = mixer(channels, rate);
        device.add(Output {
            source,
            suspended: self.clone(),
            remaining: 0,
            silent: false,
        });
        input
    }
}

struct Output {
    source: MixerSource,
    suspended: Suspension,
    remaining: u16,
    silent: bool,
}

impl Iterator for Output {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.remaining == 0 {
            self.remaining = self.channels().get();
            self.silent = self.suspended.0.load(Relaxed);
        }
        self.remaining -= 1;
        Some(if self.silent {
            0.0
        } else {
            self.source.next().unwrap_or(0.0)
        })
    }
}
impl Source for Output {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        self.source.channels()
    }
    fn sample_rate(&self) -> SampleRate {
        self.source.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::buffer::SamplesBuffer;

    #[test]
    fn android_mixer_suspends_all_voices_aligns_stereo_and_resumes_after_silence() {
        let channels = ChannelCount::new(2).unwrap();
        let rate = SampleRate::new(48000).unwrap();
        let (device, mut out) = mixer(channels, rate);
        let gate = Suspension::default();
        let input = gate.attach(&device, channels, rate);
        assert!(out.by_ref().take(128).eq(std::iter::repeat_n(0.0, 128)));
        input.add(SamplesBuffer::new(
            channels,
            rate,
            vec![0.25, -0.25, 0.125, -0.125],
        ));
        input.add(SamplesBuffer::new(
            channels,
            rate,
            vec![0.5, -0.5, 0.25, -0.25],
        ));
        assert_eq!(out.next(), Some(0.75));
        gate.set(true);
        assert_eq!(out.next(), Some(-0.75));
        assert!(out.by_ref().take(9600).eq(std::iter::repeat_n(0.0, 9600)));
        gate.set(false);
        assert_eq!(out.next(), Some(0.375));
        assert_eq!(out.next(), Some(-0.375));
        assert_eq!(out.next(), Some(0.0));
    }
}
