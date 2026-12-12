//! Typed per-frame events and the declared update stage order (ADR-0052).
//!
//! An [`EventQueue<T>`] is double buffered: events sent during frame N are readable during frame N
//! and frame N+1, then dropped at the second [`EventQueue::swap`]. A reader that wants each event
//! exactly once keeps an [`EventCursor`] and reads at least once per frame. There are no string
//! keys and no callbacks; the registry [`Events`] is keyed by the Rust type.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::fmt;

/// The fixed order of one frame. The runtime sets the current stage before each callback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UpdateStage {
    /// Platform input delivery (between frames, and the first thing of a frame's events).
    Input,
    /// Timeline advance, before the app's simulation.
    PreSimulation,
    /// `App::update`.
    Simulation,
    /// Engine tick and `App::gpu_frame`.
    PostSimulation,
    /// Extraction of render data from the scene.
    Extract,
    /// Pass compilation, the submit hook and submit.
    Render,
}

impl UpdateStage {
    /// All stages in execution order.
    pub const ALL: [Self; 6] = [
        Self::Input,
        Self::PreSimulation,
        Self::Simulation,
        Self::PostSimulation,
        Self::Extract,
        Self::Render,
    ];

    /// Position in [`UpdateStage::ALL`].
    #[must_use]
    pub fn index(self) -> usize {
        self as usize
    }

    /// Stable lower-case name.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::PreSimulation => "pre_simulation",
            Self::Simulation => "simulation",
            Self::PostSimulation => "post_simulation",
            Self::Extract => "extract",
            Self::Render => "render",
        }
    }
}

/// A reader position: events with an id below it were already delivered.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EventCursor {
    next: u64,
    missed: u64,
}

impl EventCursor {
    /// Events that were dropped before this cursor read them (it skipped more than a frame).
    #[must_use]
    pub fn missed(&self) -> u64 {
        self.missed
    }
}

/// Double-buffered queue of `T`.
#[derive(Debug, Clone)]
pub struct EventQueue<T> {
    previous: Vec<T>,
    current: Vec<T>,
    /// Id of `previous[0]`; ids grow by one per sent event and never repeat.
    base: u64,
}

impl<T> Default for EventQueue<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> EventQueue<T> {
    /// Empty queue.
    #[must_use]
    pub fn new() -> Self {
        Self {
            previous: Vec::new(),
            current: Vec::new(),
            base: 0,
        }
    }

    /// Add an event to this frame.
    pub fn send(&mut self, event: T) {
        self.current.push(event);
    }

    /// Events of the last frame, in send order.
    pub fn iter_previous(&self) -> impl Iterator<Item = &T> {
        self.previous.iter()
    }

    /// Events of this frame so far, in send order.
    pub fn iter_current(&self) -> impl Iterator<Item = &T> {
        self.current.iter()
    }

    /// Last frame's events, then this frame's (an event shows up in two consecutive frames).
    pub fn iter_all(&self) -> impl Iterator<Item = &T> {
        self.previous.iter().chain(self.current.iter())
    }

    /// Events buffered (previous plus current).
    #[must_use]
    pub fn len(&self) -> usize {
        self.previous.len() + self.current.len()
    }

    /// True when nothing is buffered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.previous.is_empty() && self.current.is_empty()
    }

    /// A cursor positioned at the oldest buffered event, so a reader created late does not count
    /// events from before it existed as missed.
    #[must_use]
    pub fn cursor(&self) -> EventCursor {
        EventCursor {
            next: self.base,
            missed: 0,
        }
    }

    /// Events not yet read by `cursor`, oldest first; advances the cursor. Events dropped before
    /// the cursor reached them are counted in [`EventCursor::missed`].
    pub fn read(&self, cursor: &mut EventCursor) -> impl Iterator<Item = &T> {
        let end = self.base + self.len() as u64;
        if cursor.next < self.base {
            cursor.missed += self.base - cursor.next;
            cursor.next = self.base;
        }
        let skip = (cursor.next - self.base) as usize;
        cursor.next = end;
        self.iter_all().skip(skip)
    }

    /// End the frame: last frame's events are dropped and this frame's become the last frame's.
    /// The runtime calls this once per frame.
    pub fn swap(&mut self) {
        self.base += self.previous.len() as u64;
        self.previous.clear();
        std::mem::swap(&mut self.previous, &mut self.current);
    }
}

trait AnyQueue: Any {
    fn swap(&mut self);
    fn clone_box(&self) -> Box<dyn AnyQueue>;
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

impl<T: Clone + 'static> AnyQueue for EventQueue<T> {
    fn swap(&mut self) {
        EventQueue::swap(self);
    }
    fn clone_box(&self) -> Box<dyn AnyQueue> {
        Box::new(self.clone())
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// One queue per event type; the runtime swaps all of them once per frame.
#[derive(Default)]
pub struct Events {
    queues: HashMap<TypeId, Box<dyn AnyQueue>>,
}

impl Clone for Events {
    fn clone(&self) -> Self {
        Self {
            queues: self
                .queues
                .iter()
                .map(|(k, q)| (*k, q.clone_box()))
                .collect(),
        }
    }
}

impl fmt::Debug for Events {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Events")
            .field("queues", &self.queues.len())
            .finish()
    }
}

impl Events {
    /// No queues yet; they are created on first use.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The queue of `T`, created on first use.
    pub fn queue_mut<T: Clone + 'static>(&mut self) -> &mut EventQueue<T> {
        self.queues
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(EventQueue::<T>::new()))
            .as_any_mut()
            .downcast_mut()
            .expect("queue type matches its TypeId")
    }

    /// The queue of `T`, or `None` if nothing was ever sent or requested.
    #[must_use]
    pub fn queue<T: Clone + 'static>(&self) -> Option<&EventQueue<T>> {
        self.queues
            .get(&TypeId::of::<T>())
            .and_then(|q| q.as_any().downcast_ref())
    }

    /// Send one event of type `T` this frame.
    pub fn send<T: Clone + 'static>(&mut self, event: T) {
        self.queue_mut::<T>().send(event);
    }

    /// Swap every queue (once per frame, by the runtime).
    pub fn swap(&mut self) {
        for q in self.queues.values_mut() {
            q.swap();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_and_two_frame_visibility() {
        let mut q = EventQueue::new();
        q.send(1);
        q.send(2);
        assert_eq!(q.iter_current().copied().collect::<Vec<_>>(), [1, 2]);
        assert_eq!(q.iter_previous().count(), 0);
        q.swap();
        q.send(3);
        assert_eq!(q.iter_all().copied().collect::<Vec<_>>(), [1, 2, 3]);
        q.swap();
        assert_eq!(q.iter_all().copied().collect::<Vec<_>>(), [3]);
        q.swap();
        assert!(q.is_empty());
    }

    #[test]
    fn late_cursor_from_the_queue_misses_nothing() {
        let mut q = EventQueue::new();
        for i in 0..3 {
            q.send(i);
            q.swap();
            q.swap();
        }
        let mut late = q.cursor();
        assert_eq!(q.read(&mut late).count(), 0);
        assert_eq!(late.missed(), 0);
        let mut default = EventCursor::default();
        let _ = q.read(&mut default).count();
        assert!(default.missed() > 0);
    }

    #[test]
    fn per_frame_cursor_delivers_each_event_once() {
        let mut q = EventQueue::new();
        let mut c = EventCursor::default();
        let mut seen = Vec::new();
        let mut n = 0;
        for frame in 0..50 {
            for _ in 0..(frame % 4) {
                q.send(n);
                n += 1;
            }
            seen.extend(q.read(&mut c).copied());
            // A second read in the same frame (another stage) sees nothing new.
            assert_eq!(q.read(&mut c).count(), 0);
            q.swap();
        }
        assert_eq!(seen, (0..n).collect::<Vec<_>>());
        assert_eq!(c.missed(), 0);
    }

    #[test]
    fn events_sent_after_a_read_in_the_same_frame_are_not_lost() {
        let mut q = EventQueue::new();
        let mut c = EventCursor::default();
        q.send('a');
        assert_eq!(q.read(&mut c).count(), 1);
        q.send('b');
        q.swap();
        let got: Vec<char> = q.read(&mut c).copied().collect();
        assert_eq!(got, ['b']);
    }

    #[test]
    fn skipping_two_frames_reports_missed() {
        let mut q = EventQueue::new();
        let mut c = EventCursor::default();
        q.send(1);
        q.swap();
        q.swap();
        q.swap();
        q.send(2);
        let got: Vec<i32> = q.read(&mut c).copied().collect();
        assert_eq!(got, [2]);
        assert_eq!(c.missed(), 1);
    }

    #[test]
    fn registry_swaps_every_type_once_and_clones() {
        let mut e = Events::new();
        e.send(7_u32);
        e.send("x");
        let copy = e.clone();
        e.swap();
        assert_eq!(e.queue::<u32>().unwrap().iter_previous().count(), 1);
        assert_eq!(e.queue::<&str>().unwrap().iter_current().count(), 0);
        assert_eq!(copy.queue::<u32>().unwrap().iter_current().count(), 1);
        assert!(e.queue::<u8>().is_none());
    }

    #[test]
    fn stages_are_ordered() {
        for (i, s) in UpdateStage::ALL.iter().enumerate() {
            assert_eq!(s.index(), i);
        }
        assert!(UpdateStage::Input < UpdateStage::Render);
    }
}
