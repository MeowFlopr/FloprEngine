use crate::spec::ModelAnimTrackSpec;

pub(crate) struct BipedCycle<'a> {
    pub running: bool,
    pub body: Option<&'a str>,
    pub pelvis: Option<&'a str>,
    pub head: Option<&'a str>,
    pub legs: [&'a str; 2],
    pub knees: [Option<&'a str>; 2],
    pub feet: [Option<&'a str>; 2],
    pub arms: [Option<&'a str>; 2],
    pub elbows: [Option<&'a str>; 2],
    pub secondary: &'a [String],
    pub stride: f32,
    pub bend: f32,
    pub elbow_bend: f32,
    pub lean: f32,
    pub bob: f32,
    pub sway: f32,
}

impl BipedCycle<'_> {
    pub(crate) fn emit(&self, duration: f32, out: &mut Vec<ModelAnimTrackSpec>) {
        let (thigh, flex, sole, height) = if self.running {
            (
                [-0.84, -0.35, 0.45, 0.90, 0.60, -0.18, -1.0, -1.03],
                [0.22, 0.58, 0.28, 0.44, 0.94, 1.0, 0.74, 0.38],
                [-4.0, 0.0, 10.0, 33.0, 40.0, 18.0, -3.0, -8.0],
                [0.0, -0.48, 0.18, 0.86],
            )
        } else {
            (
                [-0.96, -0.78, -0.42, 0.25, 0.78, 0.64, -0.13, -0.84],
                [0.06, 0.32, 0.12, 0.06, 0.22, 0.85, 1.0, 0.40],
                [-12.0, 0.0, 0.0, 4.0, 22.0, 32.0, 12.0, -5.0],
                [0.0, -0.35, 0.60, 0.85],
            )
        };
        let twist = [1.0, 0.84, 0.24, -0.55, -1.0, -0.84, -0.24, 0.55];
        let mut track =
            |target: Option<&str>, path: &str, phase: usize, pose: &dyn Fn(usize) -> [f32; 3]| {
                if let Some(target) = target {
                    let keyframes = (0..=8)
                        .map(|i| {
                            let [x, y, z] = pose((i + phase) % 8);
                            (duration * (i as f32 / 8.0), [x, y, z, 0.0])
                        })
                        .collect();
                    out.push(ModelAnimTrackSpec {
                        part: target.to_owned(),
                        path: path.to_owned(),
                        relative: true,
                        interpolation: Some("smooth".to_owned()),
                        keyframes,
                    });
                }
            };
        let rot = "rotation_deg";
        for side in 0..2 {
            let phase = side * 4;
            let knee = |i: usize| self.bend.max(0.0) * flex[i];
            let hip = |i: usize| self.stride * thigh[i];
            track(Some(self.legs[side]), rot, phase, &|i| [hip(i), 0.0, 0.0]);
            track(self.knees[side], rot, phase, &|i| [knee(i), 0.0, 0.0]);
            track(self.feet[side], rot, phase, &|i| {
                let flexion = if self.knees[side].is_some() {
                    knee(i)
                } else {
                    0.0
                };
                [
                    sole[i] * (self.stride / 30.0).clamp(-1.5, 1.5) - hip(i) - flexion,
                    0.0,
                    0.0,
                ]
            });
            track(self.arms[side], rot, phase, &|i| [-0.72 * hip(i), 0.0, 0.0]);
            track(self.elbows[side], rot, phase, &|i| {
                [
                    -self.elbow_bend.max(0.0) * (0.65 + 0.30 * thigh[i]),
                    0.0,
                    0.0,
                ]
            });
        }
        if self.bob.abs() > 1e-4 {
            track(self.pelvis.or(self.body), "translation", 0, &|i| {
                [0.0, self.bob * height[i % 4], 0.0]
            });
        }
        track(self.pelvis, rot, 0, &|i| {
            [0.0, 4.0 * twist[i], -2.5 * twist[(i + 6) % 8]]
        });
        if self.body != self.pelvis && (self.running || self.pelvis.is_some()) {
            track(self.body, rot, 0, &|i| {
                [self.lean + 2.5 * height[i % 4], -4.5 * twist[i], 0.0]
            });
        }
        track(self.head, rot, 0, &|i| {
            [-0.45 * self.lean - height[i % 4], twist[i], 0.0]
        });
        for (index, part) in self.secondary.iter().enumerate() {
            track(Some(part), rot, 0, &|i| {
                let lagged = (i + 7 - index % 3) % 8;
                [
                    0.6 * self.lean + self.sway * height[lagged % 4],
                    0.0,
                    0.35 * self.sway * twist[lagged],
                ]
            });
        }
    }
}
