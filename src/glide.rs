//! How a page glides on after a flick, like a wheel that is pushed: another push while it still turns makes it faster.
//! Speeds are in pixels per second, and times in seconds.

/// The speed falls by e to the power of this each second, and by a steady part, which ends the slow rest of a glide sooner.
const DRAG: f64 = 2.2;
const BRAKE: f64 = 60.0;
/// Slower fingers do not push the page.
const SLOWEST_PUSH: f64 = 50.0;
/// A finger that stays on the page for longer than this has stopped it for good.
const LONGEST_PUSH: f64 = 0.4;
const FASTEST: f64 = 30000.0;
/// If speeds only added up, so would the ways, and ten flicks would go ten times as far as one. To get far on a long page,
/// each flick in a row counts for this much more than the one before, unless the page was slow again.
const GAIN: f64 = 0.6;
const HIGHEST_GAIN: f64 = 8.0;
const SLOW: f64 = 300.0;

#[derive(Default)]
pub struct Glide {
    velocity: (f64, f64),
    /// The speed that the page had when it was last touched.
    before: (f64, f64),
    pushes_in_a_row: u32,
}

impl Glide {
    pub fn moves(&self) -> bool {
        self.velocity != (0.0, 0.0)
    }

    pub fn touch(&mut self) {
        self.before = std::mem::take(&mut self.velocity);
    }

    pub fn stop(&mut self) {
        *self = Self::default();
    }

    /// Fingers left the page with this speed, so long after they came down. Returns whether it glides on.
    pub fn push(&mut self, x: f64, y: f64, touched_for: f64) -> bool {
        let before = std::mem::take(&mut self.before);
        self.velocity = (0.0, 0.0);
        let speed = x.hypot(y);
        if speed < SLOWEST_PUSH {
            self.pushes_in_a_row = 0;
            return false;
        }
        // What the page still had only counts along the new way, and not at all against it.
        let along = if touched_for <= LONGEST_PUSH { ((before.0 * x + before.1 * y) / speed).max(0.0) } else { 0.0 };
        self.pushes_in_a_row = if along > SLOW { self.pushes_in_a_row + 1 } else { 0 };
        let gain = (1.0 + GAIN * self.pushes_in_a_row as f64).min(HIGHEST_GAIN);
        let faster = (speed * gain + along).min(FASTEST) / speed;
        self.velocity = (x * faster, y * faster);
        true
    }

    /// How far the page goes in this time. It stands still in the end.
    pub fn step(&mut self, time: f64) -> (f64, f64) {
        let speed = self.velocity.0.hypot(self.velocity.1);
        if speed == 0.0 {
            return (0.0, 0.0);
        }
        // The speed at a time t is (speed + rest) * e^(-DRAG * t) - rest.
        let rest = BRAKE / DRAG;
        let time = time.min(((speed + rest) / rest).ln() / DRAG);
        let left = (speed + rest) * (-DRAG * time).exp() - rest;
        let way = (speed - left) / DRAG - rest * time;
        let direction = (self.velocity.0 / speed, self.velocity.1 / speed);
        self.velocity = if left < 1.0 { (0.0, 0.0) } else { (direction.0 * left, direction.1 * left) };
        (direction.0 * way, direction.1 * way)
    }
}

/// The notches of a mouse wheel, which go further when they come quickly one after the other. A wheel does not tell when it is
/// let go, so there is no glide.
#[derive(Default)]
pub struct Wheel {
    /// Goes up by one with each notch, and down by e in the time WHEEL_MEMORY.
    turned: f64,
    last: f64,
}

const WHEEL_MEMORY: f64 = 0.5;
/// Up to this, which is about five notches a second, each has its usual length.
const WHEEL_SLOW: f64 = 3.0;
const WHEEL_GAIN: f64 = 0.35;
const WHEEL_HIGHEST_GAIN: f64 = 6.0;

impl Wheel {
    /// How much further than usual the page goes for so many notches, or parts of one, at this time.
    pub fn turn(&mut self, notches: f64, now: f64) -> f64 {
        // The other way it starts anew.
        if self.turned * notches < 0.0 {
            self.turned = 0.0;
        }
        self.turned = self.turned * (-(now - self.last).max(0.0) / WHEEL_MEMORY).exp() + notches;
        self.last = now;
        (1.0 + WHEEL_GAIN * (self.turned.abs() - WHEEL_SLOW).max(0.0)).min(WHEEL_HIGHEST_GAIN)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(glide: &mut Glide, frame: f64) -> f64 {
        let mut way = 0.0;
        while glide.moves() {
            way += glide.step(frame).1;
        }
        way
    }

    #[test]
    fn glides() {
        let mut glide = Glide::default();
        assert!(glide.push(0.0, 2000.0, 0.1));
        let once = run(&mut glide, 1.0 / 60.0);
        assert!((700.0..900.0).contains(&once), "{once}");
        // A screen with more frames shows the same.
        glide.push(0.0, 2000.0, 0.1);
        assert!((run(&mut glide, 1.0 / 144.0) - once).abs() < 2.0);
        // Another push adds to the speed, but not after a rest, nor the other way.
        let again = |y: f64, touched_for| {
            let mut glide = Glide::default();
            glide.push(0.0, 2000.0, 0.1);
            glide.step(0.1);
            glide.touch();
            assert!(!glide.moves());
            glide.push(0.0, y, touched_for);
            run(&mut glide, 1.0 / 60.0)
        };
        assert!(again(2000.0, 0.15) > once * 1.7);
        assert!((again(2000.0, 1.0) - once).abs() < 1.0);
        assert!((again(-2000.0, 0.15) + once).abs() < 1.0);
        assert!(!glide.push(0.0, 20.0, 0.1));
        // Six quick flicks go much further than six slow ones.
        let mut glide = Glide::default();
        let mut way = 0.0;
        for _ in 0..6 {
            glide.touch();
            glide.push(0.0, 2000.0, 0.1);
            way += glide.step(0.15).1;
        }
        assert!(way + run(&mut glide, 1.0 / 60.0) > once * 10.0);
    }

    #[test]
    fn wheel_goes_faster() {
        let gain = |notches: u32, pause: f64| {
            let mut wheel = Wheel::default();
            (0..notches).map(|n| wheel.turn(1.0, n as f64 * pause)).last().unwrap()
        };
        assert_eq!(gain(30, 0.25), 1.0);
        assert_eq!(gain(3, 0.03), 1.0);
        assert!(gain(8, 0.04) > 1.8);
        assert_eq!(gain(200, 0.01), WHEEL_HIGHEST_GAIN);
        // The other way it is slow again.
        let mut wheel = Wheel::default();
        for n in 0..20 {
            wheel.turn(1.0, n as f64 * 0.03);
        }
        assert_eq!(wheel.turn(-1.0, 0.6), 1.0);
    }
}
