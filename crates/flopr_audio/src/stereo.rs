use crate::spatial::Control;
use rodio::{ChannelCount, SampleRate, Source};
use std::sync::Arc;
use std::time::Duration;

pub(super) struct Stereo<S> {
    source: S,
    control: Arc<Control>,
    current: [f32; 3],
    smoothing: f32,
    lowpass: f32,
    filtered: f32,
    right: Option<f32>,
}

impl<S: Source> Stereo<S> {
    pub(super) fn new(source: S, control: Arc<Control>, looping: bool) -> Self {
        let rate = source.sample_rate().get() as f32;
        let mut current = control.read();
        if looping {
            current[0] = 0.0;
            current[1] = 0.0;
        }
        Self {
            source,
            control,
            current,
            smoothing: 1.0 - (-1.0 / (0.004 * rate)).exp(),
            lowpass: 1.0 - (-std::f32::consts::TAU * 850.0 / rate).exp(),
            filtered: 0.0,
            right: None,
        }
    }
}

impl<S: Source> Iterator for Stereo<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if let Some(sample) = self.right.take() {
            return Some(sample);
        }
        let mut goal = self.control.read();
        if self.control.stopped() {
            if self.current[0].max(self.current[1]) < 1.0e-5 {
                return None;
            }
            goal[0] = 0.0;
            goal[1] = 0.0;
        }
        let channels = self.source.channels().get();
        let mut mono = 0.0;
        for _ in 0..channels {
            mono += self.source.next()?;
        }
        mono /= channels as f32;
        for (now, target) in self.current.iter_mut().zip(goal) {
            *now += (target - *now) * self.smoothing;
        }
        self.filtered += self.lowpass * (mono - self.filtered);
        let sample = mono + (self.filtered - mono) * self.current[2];
        self.right = Some(sample * self.current[1]);
        Some(sample * self.current[0])
    }
}

impl<S: Source> Source for Stereo<S> {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::new(2).unwrap()
    }
    fn sample_rate(&self) -> SampleRate {
        self.source.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.source.total_duration()
    }
}
