//! Which wallpaper goes on which screen next.
//!
//! - **A shuffle with no repeats**: every wallpaper is shown once per pass before any comes back.
//!   The pass is a shuffled deck; favourites are in it twice.
//! - **Never the same work twice in a row**, as long as the collection allows it. A work that
//!   would otherwise be left alone at the end of the pass is picked early, so the pass never ends
//!   on repeats.
//! - **Per screen, the shape comes first**: a picture fitting the screen is preferred, even shown
//!   again, over one Windows would crop. (The app also adds every screen's ratio to the searches,
//!   so fitting pictures keep coming.)
//!
//! The state is serializable, so the app can save it and carry the pass over a restart.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

/// How close a picture's aspect ratio must be to a screen's to count as fitting it.
pub const RATIO_TOLERANCE: f64 = 0.02;

/// A wallpaper that can be shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub id: String,
    pub work: String,
    /// In pixels; `None` when unknown (then it fits no screen in particular).
    pub size: Option<(u32, u32)>,
    pub favourite: bool,
}

/// A screen, in physical pixels on the virtual desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    pub id: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// How several screens are filled.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// One work at a time, a different picture of it on each screen.
    #[default]
    Coordinated,
    /// Each screen gets its own picture, from different works.
    Independent,
    /// One picture stretched across every screen.
    Panorama,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Assignment {
    /// `(screen id, picture id)` for each screen, in the order the screens were given.
    PerScreen(Vec<(String, String)>),
    /// One picture across all screens.
    Span(String),
}

/// Where the rotation stands. Save it between runs to keep the pass going.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RotationState {
    /// What is left to show in this pass, in order.
    deck: Vec<String>,
    /// What this pass already showed.
    shown: Vec<String>,
    /// The work each screen showed last (`span` for the panorama).
    last_work: BTreeMap<String, String>,
}

const SPAN_KEY: &str = "span";

/// What one pick must take into account.
struct Want<'a> {
    /// The screen's aspect ratio (`None`: any picture fits).
    shape: Option<f64>,
    /// Works to avoid: the screen's last one, and in independent mode those already picked.
    avoid: Vec<&'a str>,
    /// Pictures already on a screen this round.
    picked: &'a [String],
    /// How many pictures each round takes from the deck, to see a work coming that would be
    /// left alone at the end of the pass.
    per_round: usize,
}

pub struct Rotation {
    state: RotationState,
    rng: fastrand::Rng,
}

impl Rotation {
    pub fn new(state: RotationState) -> Self {
        Self {
            state,
            rng: fastrand::Rng::new(),
        }
    }

    /// Same picks for the same seed, for tests.
    pub fn with_seed(state: RotationState, seed: u64) -> Self {
        Self {
            state,
            rng: fastrand::Rng::with_seed(seed),
        }
    }

    pub fn state(&self) -> &RotationState {
        &self.state
    }

    /// Picks the next wallpapers. `None` when there is no picture or no screen.
    pub fn next(
        &mut self,
        pictures: &[Picture],
        screens: &[Screen],
        mode: Mode,
    ) -> Option<Assignment> {
        if pictures.is_empty() || screens.is_empty() {
            return None;
        }
        let by_id: HashMap<&str, &Picture> = pictures.iter().map(|p| (p.id.as_str(), p)).collect();
        self.sync(pictures, &by_id);
        let last_work = self.state.last_work.clone();
        let last = |key: &str| {
            last_work
                .get(key)
                .map(String::as_str)
                .into_iter()
                .collect::<Vec<_>>()
        };
        let shape_of = |s: &Screen| ratio(s.width, s.height);

        let assignment = match mode {
            Mode::Panorama => {
                let (width, height) = span(screens);
                let want = Want {
                    shape: ratio(width, height),
                    avoid: last(SPAN_KEY),
                    picked: &[],
                    per_round: 1,
                };
                let pick = self.pick(&by_id, pictures, &want);
                self.state.last_work =
                    BTreeMap::from([(SPAN_KEY.to_string(), by_id[pick.as_str()].work.clone())]);
                Assignment::Span(pick)
            }
            Mode::Independent => {
                let mut picked: Vec<String> = Vec::new();
                for screen in screens {
                    let mut avoid = last(&screen.id);
                    avoid.extend(picked.iter().map(|id| by_id[id.as_str()].work.as_str()));
                    let want = Want {
                        shape: shape_of(screen),
                        avoid,
                        picked: &picked,
                        per_round: screens.len(),
                    };
                    let pick = self.pick(&by_id, pictures, &want);
                    picked.push(pick);
                }
                self.remember(screens, &picked, &by_id);
                Assignment::PerScreen(screens.iter().map(|s| s.id.clone()).zip(picked).collect())
            }
            Mode::Coordinated => {
                // The screen with the most fitting pictures left chooses the work (the largest on
                // a tie); the others then take a picture of that work fitting their own shape.
                let mut order: Vec<usize> = (0..screens.len()).collect();
                order.sort_by_key(|&i| {
                    let s = &screens[i];
                    let fitting = self
                        .state
                        .deck
                        .iter()
                        .filter(|id| fits(by_id[id.as_str()], shape_of(s)))
                        .count();
                    std::cmp::Reverse((fitting, u64::from(s.width) * u64::from(s.height)))
                });
                let mut picks: Vec<Option<String>> = vec![None; screens.len()];
                let mut picked: Vec<String> = Vec::new();
                let mut work: Option<String> = None;
                for i in order {
                    let pick = match &work {
                        None => {
                            // All screens avoid the work they showed last.
                            let avoid = screens.iter().flat_map(|s| last(&s.id)).collect();
                            self.pick(
                                &by_id,
                                pictures,
                                &Want {
                                    shape: shape_of(&screens[i]),
                                    avoid,
                                    picked: &picked,
                                    per_round: 1,
                                },
                            )
                        }
                        Some(w) => {
                            self.pick_of_work(&by_id, pictures, w, shape_of(&screens[i]), &picked)
                        }
                    };
                    work.get_or_insert_with(|| by_id[pick.as_str()].work.clone());
                    picked.push(pick.clone());
                    picks[i] = Some(pick);
                }
                let picks: Vec<String> = picks
                    .into_iter()
                    .map(|p| p.expect("every screen got a picture"))
                    .collect();
                self.remember(screens, &picks, &by_id);
                Assignment::PerScreen(screens.iter().map(|s| s.id.clone()).zip(picks).collect())
            }
        };
        Some(assignment)
    }

    fn remember(&mut self, screens: &[Screen], picks: &[String], by_id: &HashMap<&str, &Picture>) {
        self.state.last_work = screens
            .iter()
            .zip(picks)
            .map(|(s, id)| (s.id.clone(), by_id[id.as_str()].work.clone()))
            .collect();
    }

    /// Drops deleted pictures from the pass and deals new ones into it.
    fn sync(&mut self, pictures: &[Picture], by_id: &HashMap<&str, &Picture>) {
        let mut copies: HashMap<&str, usize> = HashMap::new();
        self.state.deck.retain(|id| match by_id.get(id.as_str()) {
            Some(p) => {
                let n = copies.entry(p.id.as_str()).or_default();
                *n += 1;
                *n <= copies_of(p)
            }
            None => false,
        });
        self.state
            .shown
            .retain(|id| by_id.contains_key(id.as_str()));

        let in_pass: HashSet<&str> = self
            .state
            .deck
            .iter()
            .chain(&self.state.shown)
            .map(String::as_str)
            .collect();
        let new: Vec<&Picture> = pictures
            .iter()
            .filter(|p| !in_pass.contains(p.id.as_str()))
            .collect();
        for picture in new {
            for _ in 0..copies_of(picture) {
                let at = self.rng.usize(0..=self.state.deck.len());
                self.state.deck.insert(at, picture.id.clone());
            }
        }
    }

    /// Starts a new pass with every picture, except those already on a screen this round.
    fn new_pass(&mut self, pictures: &[Picture], exclude: &[String]) {
        let mut deck: Vec<String> = Vec::new();
        for picture in pictures.iter().filter(|p| !exclude.contains(&p.id)) {
            for _ in 0..copies_of(picture) {
                deck.push(picture.id.clone());
            }
        }
        self.rng.shuffle(&mut deck);
        self.state.deck = deck;
        self.state.shown.clear();
    }

    /// Takes the deck card at `index` out of the pass.
    fn take(&mut self, index: usize) -> String {
        let id = self.state.deck.remove(index);
        if !self.state.shown.contains(&id) {
            self.state.shown.push(id.clone());
        }
        id
    }

    /// The next picture from the deck; starts a new pass when the deck has nothing left.
    fn pick(
        &mut self,
        by_id: &HashMap<&str, &Picture>,
        pictures: &[Picture],
        want: &Want<'_>,
    ) -> String {
        if let Some(index) = self.choose(by_id, want) {
            return self.take(index);
        }
        self.new_pass(pictures, want.picked);
        if let Some(index) = self.choose(by_id, want) {
            return self.take(index);
        }
        // Fewer pictures than screens: one has to appear twice.
        first_fitting(pictures, want.shape, |_| true).unwrap_or_else(|| pictures[0].id.clone())
    }

    /// A picture of `work` for one more screen, by preference: from the deck and fitting; shown
    /// already but fitting; from the deck; shown already; else from another work.
    fn pick_of_work(
        &mut self,
        by_id: &HashMap<&str, &Picture>,
        pictures: &[Picture],
        work: &str,
        shape: Option<f64>,
        picked: &[String],
    ) -> String {
        let usable = |p: &Picture| p.work == work && !picked.contains(&p.id);
        let in_deck = |fit: bool| {
            self.state.deck.iter().position(|id| {
                usable(by_id[id.as_str()]) && (!fit || fits(by_id[id.as_str()], shape))
            })
        };
        if let Some(index) = in_deck(true) {
            return self.take(index);
        }
        if let Some(id) = pictures.iter().find(|p| usable(p) && fits(p, shape)) {
            return id.id.clone();
        }
        if let Some(index) = in_deck(false) {
            return self.take(index);
        }
        if let Some(id) = pictures.iter().find(|p| usable(p)) {
            return id.id.clone();
        }
        self.pick(
            by_id,
            pictures,
            &Want {
                shape,
                avoid: Vec::new(),
                picked,
                per_round: 1,
            },
        )
    }

    /// The deck index to draw, by preference:
    /// 1. a work that must go now, or the end of the pass would repeat it;
    /// 2. a card of a work to keep, fitting the screen;
    /// 3. a card of a work to keep;
    /// 4. a card fitting the screen;
    /// 5. any card.
    fn choose(&self, by_id: &HashMap<&str, &Picture>, want: &Want<'_>) -> Option<usize> {
        let cards: Vec<(usize, &Picture)> = self
            .state
            .deck
            .iter()
            .enumerate()
            .map(|(i, id)| (i, by_id[id.as_str()]))
            .filter(|(_, p)| !want.picked.contains(&p.id))
            .collect();
        if cards.is_empty() {
            return None;
        }
        let first =
            |ok: &dyn Fn(&Picture) -> bool| cards.iter().find(|(_, p)| ok(p)).map(|(i, _)| *i);
        let allowed = |p: &Picture| !want.avoid.contains(&p.work.as_str());

        if let Some(work) = self.urgent_work(&cards, want) {
            return first(&|p| p.work == work && fits(p, want.shape))
                .or_else(|| first(&|p| p.work == work));
        }
        first(&|p| allowed(p) && fits(p, want.shape))
            .or_else(|| first(&|p| allowed(p)))
            .or_else(|| first(&|p| fits(p, want.shape)))
            .or_else(|| first(&|_| true))
    }

    /// A work that must be shown now so the rest of the pass can still alternate. With one picture
    /// per round, that is a work holding more than half of the deck; with `k` per round, a work
    /// with as many cards as rounds left.
    fn urgent_work<'p>(&self, cards: &[(usize, &'p Picture)], want: &Want<'_>) -> Option<&'p str> {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for (_, p) in cards {
            *counts.entry(p.work.as_str()).or_default() += 1;
        }
        let n = cards.len();
        let urgent = |count: usize| {
            if want.per_round <= 1 {
                2 * count > n
            } else {
                // `cards` excludes this round's earlier picks: count rounds from the round's start.
                let rounds_left = (n + want.picked.len()).div_ceil(want.per_round);
                count >= rounds_left
            }
        };
        counts
            .into_iter()
            .find(|(work, count)| urgent(*count) && !want.avoid.contains(work))
            .map(|(work, _)| work)
    }
}

fn copies_of(picture: &Picture) -> usize {
    if picture.favourite { 2 } else { 1 }
}

fn ratio(width: u32, height: u32) -> Option<f64> {
    (width > 0 && height > 0).then(|| f64::from(width) / f64::from(height))
}

/// Whether the picture's shape fits a screen of the given ratio (any picture fits an unknown one).
fn fits(picture: &Picture, shape: Option<f64>) -> bool {
    let Some(target) = shape else { return true };
    let Some(actual) = picture.size.and_then(|(w, h)| ratio(w, h)) else {
        return false;
    };
    (actual - target).abs() / target <= RATIO_TOLERANCE
}

/// A picture chosen outside the pass, fitting ones first.
fn first_fitting(
    pictures: &[Picture],
    shape: Option<f64>,
    ok: impl Fn(&Picture) -> bool,
) -> Option<String> {
    pictures
        .iter()
        .find(|p| ok(p) && fits(p, shape))
        .or_else(|| pictures.iter().find(|p| ok(p)))
        .map(|p| p.id.clone())
}

/// The size of the rectangle covering every screen.
fn span(screens: &[Screen]) -> (u32, u32) {
    let left = screens.iter().map(|s| i64::from(s.x)).min().unwrap_or(0);
    let top = screens.iter().map(|s| i64::from(s.y)).min().unwrap_or(0);
    let right = screens
        .iter()
        .map(|s| i64::from(s.x) + i64::from(s.width))
        .max()
        .unwrap_or(0);
    let bottom = screens
        .iter()
        .map(|s| i64::from(s.y) + i64::from(s.height))
        .max()
        .unwrap_or(0);
    (
        (right - left).clamp(0, i64::from(u32::MAX)) as u32,
        (bottom - top).clamp(0, i64::from(u32::MAX)) as u32,
    )
}
