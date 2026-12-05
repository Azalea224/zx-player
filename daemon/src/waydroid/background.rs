//! The background mode (docs/api.md, `SetBackground`; integration doc
//! §6.26): while its window isn't in use, Android is first muted and later
//! frozen, and both are undone, in order, when the window is used again.
//!
//! * **Muted:** Android's media volume is set to 0 over the adb channel,
//!   and the volume it had is written down first. Android keeps a volume
//!   across restarts, so what is written down is a file: a daemon that
//!   starts anew, or an Android that stopped while muted, still gets its
//!   volume back the next time it is up.
//! * **Frozen:** `ContainerManager.Freeze`, as Android's own suspend does
//!   (§2.4), but with app windows open. Never while something needs
//!   Android awake (an install, a store, a start): `Busy` then.
//! * **Undone** by the level `""`, by a `LaunchApp`, when the caller that
//!   asked leaves the bus (service.rs), and when nobody is left who asked
//!   (a daemon that starts anew).

use std::path::{Path, PathBuf};

use async_trait::async_trait;
use tokio::sync::{watch, Mutex};
use tracing::{debug, info, warn};

use crate::backend::{Error, Result, State, Status};

/// How far Android is put to rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Level {
    #[default]
    Off,
    Muted,
    Frozen,
}

impl Level {
    /// As the API has it: `""`, `muted` or `frozen`.
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Off => "",
            Level::Muted => "muted",
            Level::Frozen => "frozen",
        }
    }

    pub fn parse(level: &str) -> Result<Level> {
        match level {
            "" => Ok(Level::Off),
            "muted" => Ok(Level::Muted),
            "frozen" => Ok(Level::Frozen),
            other => Err(Error::InvalidArgument(format!(
                "not a background level: {other:?} (\"\", muted or frozen)"
            ))),
        }
    }
}

/// Android's media volume, over the adb channel (adb.rs).
#[async_trait]
pub trait Media: Send + Sync {
    /// The volume's index now.
    async fn volume(&self) -> Result<u32>;
    async fn set_volume(&self, index: u32) -> Result<()>;
}

/// What the background mode needs from the backend, so tests can fake it.
#[async_trait]
pub trait Host: Send + Sync {
    /// Re-probe, publish and return the status.
    async fn status(&self) -> Status;
    /// `ContainerManager.Freeze`, without D-Bus-activating the container service.
    async fn freeze(&self) -> Result<()>;
    /// `ContainerManager.Unfreeze`, likewise.
    async fn unfreeze(&self) -> Result<()>;
    /// What needs Android awake right now, in words: an install, a
    /// removal, a store on its way, an app being opened. `None` when
    /// nothing does.
    fn busy(&self) -> Option<String>;
    /// The adb channel into a running, awake Android, opened for one
    /// change. `Unavailable` where it can't be.
    async fn media(&self) -> Result<Box<dyn Media + '_>>;
}

/// What was done to Android and isn't undone yet. Kept in a file, since
/// Android keeps a volume longer than a daemon lives.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Record {
    /// The media volume Android had before it was muted.
    volume: Option<u32>,
    /// The container was frozen by the background mode.
    froze: bool,
}

impl Record {
    fn parse(text: &str) -> Record {
        let value = |key: &str| {
            text.lines()
                .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
                .map(str::trim)
        };
        Record {
            volume: value("volume").and_then(|v| v.parse().ok()),
            froze: value("frozen") == Some("1"),
        }
    }

    fn text(&self) -> String {
        let mut out = String::new();
        if let Some(volume) = self.volume {
            out.push_str(&format!("volume={volume}\n"));
        }
        if self.froze {
            out.push_str("frozen=1\n");
        }
        out
    }

    /// Nothing owed: no file.
    fn save(&self, file: &Path) -> std::io::Result<()> {
        let text = self.text();
        if text.is_empty() {
            return match std::fs::remove_file(file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let part = file.with_extension("part");
        std::fs::write(&part, text)?;
        std::fs::rename(&part, file)
    }
}

struct Inner {
    level: Level,
    record: Record,
}

pub struct Background {
    /// Where the record is kept; `None` keeps it in memory only.
    file: Option<PathBuf>,
    /// Held for a whole change, so changes take turns.
    inner: Mutex<Inner>,
    /// The `Background` property.
    level: watch::Sender<String>,
}

impl Background {
    /// With what an earlier daemon left in `file`, if anything.
    pub fn new(file: Option<PathBuf>) -> Self {
        let record = file
            .as_deref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map(|text| Record::parse(&text))
            .unwrap_or_default();
        if record != Record::default() {
            info!(?record, "an earlier background mode left Android changed");
        }
        Self {
            file,
            inner: Mutex::new(Inner {
                level: Level::Off,
                record,
            }),
            level: watch::channel(String::new()).0,
        }
    }

    /// The level as the API's `Background` property has it.
    pub fn subscribe(&self) -> watch::Receiver<String> {
        self.level.subscribe()
    }

    fn keep(&self, inner: &Inner) {
        if let Some(file) = &self.file {
            if let Err(e) = inner.record.save(file) {
                warn!("writing {}: {e}", file.display());
            }
        }
    }

    fn publish(&self, inner: &Inner) {
        let level = inner.level.as_str();
        self.level.send_if_modified(|now| {
            if now == level {
                return false;
            }
            info!(level, "background level");
            level.clone_into(now);
            true
        });
    }

    /// `SetBackground`: brings Android to `level`, a step at a time.
    pub async fn set(&self, host: &dyn Host, level: Level) -> Result<()> {
        let mut inner = self.inner.lock().await;
        let end = match level {
            Level::Off => self.end(&mut inner, host).await,
            Level::Muted => self.mute(&mut inner, host).await,
            Level::Frozen => self.freeze(&mut inner, host).await,
        };
        self.publish(&inner);
        end
    }

    /// Awake, and silent.
    async fn mute(&self, inner: &mut Inner, host: &dyn Host) -> Result<()> {
        // Back from frozen: awake again, and still muted.
        self.thaw(inner, host).await?;
        let st = host.status().await;
        if st.state != State::Running || !st.ready {
            return Err(Error::NotRunning(
                "Android isn't up and awake: nothing to mute".into(),
            ));
        }
        if inner.record.volume.is_none() {
            let media = host.media().await?;
            let volume = media.volume().await?;
            // Silent already: the user's own doing, and left as it is.
            if volume > 0 {
                // Written down before Android is told: a volume of 0 that
                // nobody remembers would stay.
                inner.record.volume = Some(volume);
                self.keep(inner);
                media.set_volume(0).await?;
                info!(volume, "muted Android");
            }
        }
        inner.level = Level::Muted;
        Ok(())
    }

    /// Asleep. A mute stays as it is: the caller mutes first if it wants
    /// to, and a frozen Android makes no sound either way.
    async fn freeze(&self, inner: &mut Inner, host: &dyn Host) -> Result<()> {
        let st = host.status().await;
        match st.state {
            // By an earlier call, or by Android itself with no window open.
            State::Frozen => {
                inner.level = Level::Frozen;
                return Ok(());
            }
            State::Running if st.ready => {}
            State::Running | State::Starting => {
                return Err(Error::Busy(
                    "Android is still starting: it stays awake".into(),
                ))
            }
            _ => {
                return Err(Error::NotRunning(format!(
                    "Android is {}: nothing to freeze",
                    st.state.as_str()
                )))
            }
        }
        if let Some(what) = host.busy() {
            return Err(Error::Busy(format!("{what}: Android stays awake")));
        }
        host.freeze().await?;
        inner.record.froze = true;
        self.keep(inner);
        inner.level = Level::Frozen;
        Ok(())
    }

    /// Everything undone, in order: awake first, then audible.
    async fn end(&self, inner: &mut Inner, host: &dyn Host) -> Result<()> {
        self.thaw(inner, host).await?;
        self.unmute(inner, host).await;
        inner.level = Level::Off;
        Ok(())
    }

    /// Unfreezes what the background mode froze. An Android that sleeps
    /// by itself (no window open) is left asleep.
    async fn thaw(&self, inner: &mut Inner, host: &dyn Host) -> Result<()> {
        if !inner.record.froze {
            return Ok(());
        }
        if host.status().await.state == State::Frozen {
            host.unfreeze().await?;
        }
        inner.record.froze = false;
        self.keep(inner);
        Ok(())
    }

    /// Gives Android its volume back, if it is up to be told. Otherwise
    /// the volume stays owed, and `settle` pays it when Android is next
    /// awake. A volume that isn't 0 any more is the user's, and stays.
    async fn unmute(&self, inner: &mut Inner, host: &dyn Host) {
        let Some(volume) = inner.record.volume else {
            return;
        };
        let st = host.status().await;
        if st.state != State::Running || !st.ready {
            debug!(
                volume,
                "Android isn't awake: its volume is given back later"
            );
            return;
        }
        let back = async {
            let media = host.media().await?;
            if media.volume().await? == 0 {
                media.set_volume(volume).await?;
            }
            Ok::<(), Error>(())
        };
        match back.await {
            Ok(()) => {
                info!(volume, "Android's volume is back");
                inner.record.volume = None;
                self.keep(inner);
            }
            Err(e) => warn!("Android's volume ({volume}) couldn't be given back yet: {e}"),
        }
    }

    /// Android's state changed, or the daemon just started. With Android
    /// gone, the level is off (a volume it had stays owed). With nobody
    /// asking for a level, whatever is still owed is undone: what an
    /// earlier daemon left, or a volume Android couldn't be given back
    /// when the level was taken away.
    pub async fn settle(&self, host: &dyn Host, st: &Status) {
        let mut inner = self.inner.lock().await;
        if !st.state.is_up() {
            if inner.level != Level::Off || inner.record.froze {
                inner.level = Level::Off;
                inner.record.froze = false;
                self.keep(&inner);
            }
        } else if inner.level == Level::Off {
            if let Err(e) = self.thaw(&mut inner, host).await {
                warn!("Android is still frozen from the background mode: {e}");
            } else {
                self.unmute(&mut inner, host).await;
            }
        }
        self.publish(&inner);
    }

    /// After a change that woke a frozen Android for itself (an install,
    /// a removal): asleep again, if that is still the level.
    pub async fn resume(&self, host: &dyn Host) {
        let mut inner = self.inner.lock().await;
        if inner.level != Level::Frozen {
            return;
        }
        let st = host.status().await;
        if st.state != State::Running || !st.ready || host.busy().is_some() {
            return;
        }
        match host.freeze().await {
            Ok(()) => {
                inner.record.froze = true;
                self.keep(&inner);
            }
            Err(e) => warn!("could not freeze Android again for the background: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as StdMutex;

    /// An Android with a volume, and a list of what was done to it.
    struct Fake {
        st: StdMutex<Status>,
        volume: StdMutex<u32>,
        busy: StdMutex<Option<String>>,
        /// adb can't be used: why.
        no_adb: StdMutex<Option<Error>>,
        /// Android doesn't take a volume.
        deaf: StdMutex<bool>,
        calls: StdMutex<Vec<String>>,
    }

    impl Fake {
        fn new(state: State, ready: bool, volume: u32) -> Fake {
            Fake {
                st: StdMutex::new(Status {
                    state,
                    ready,
                    ..Default::default()
                }),
                volume: StdMutex::new(volume),
                busy: StdMutex::new(None),
                no_adb: StdMutex::new(None),
                deaf: StdMutex::new(false),
                calls: StdMutex::new(Vec::new()),
            }
        }

        fn up(volume: u32) -> Fake {
            Fake::new(State::Running, true, volume)
        }

        fn state(&self) -> State {
            self.st.lock().unwrap().state
        }

        fn set_state(&self, state: State) -> Status {
            let mut st = self.st.lock().unwrap();
            st.state = state;
            st.clone()
        }

        fn volume(&self) -> u32 {
            *self.volume.lock().unwrap()
        }

        fn calls(&self) -> Vec<String> {
            std::mem::take(&mut *self.calls.lock().unwrap())
        }

        fn log(&self, call: impl Into<String>) {
            self.calls.lock().unwrap().push(call.into());
        }
    }

    struct FakeMedia<'a>(&'a Fake);

    #[async_trait]
    impl Media for FakeMedia<'_> {
        async fn volume(&self) -> Result<u32> {
            Ok(self.0.volume())
        }

        async fn set_volume(&self, index: u32) -> Result<()> {
            self.0.log(format!("volume {index}"));
            if *self.0.deaf.lock().unwrap() {
                return Err(Error::Timeout("adb took longer than 20 s".into()));
            }
            *self.0.volume.lock().unwrap() = index;
            Ok(())
        }
    }

    #[async_trait]
    impl Host for Fake {
        async fn status(&self) -> Status {
            self.st.lock().unwrap().clone()
        }

        async fn freeze(&self) -> Result<()> {
            self.log("freeze");
            self.set_state(State::Frozen);
            Ok(())
        }

        async fn unfreeze(&self) -> Result<()> {
            self.log("unfreeze");
            self.set_state(State::Running);
            Ok(())
        }

        fn busy(&self) -> Option<String> {
            self.busy.lock().unwrap().clone()
        }

        async fn media(&self) -> Result<Box<dyn Media + '_>> {
            // adbd doesn't answer while Android is frozen.
            assert_eq!(self.state(), State::Running, "adb while not awake");
            if let Some(e) = self.no_adb.lock().unwrap().take() {
                return Err(e);
            }
            Ok(Box::new(FakeMedia(self)))
        }
    }

    fn level(bg: &Background) -> String {
        bg.subscribe().borrow().clone()
    }

    #[test]
    fn levels_are_the_apis_words() {
        for l in [Level::Off, Level::Muted, Level::Frozen] {
            assert_eq!(Level::parse(l.as_str()).unwrap(), l);
        }
        assert!(matches!(
            Level::parse("off"),
            Err(Error::InvalidArgument(_))
        ));
    }

    #[test]
    fn the_record_is_a_file_only_while_something_is_owed() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("zx-player").join("background");
        let record = Record {
            volume: Some(11),
            froze: true,
        };
        record.save(&file).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text, "volume=11\nfrozen=1\n");
        assert_eq!(Record::parse(&text), record);
        Record::default().save(&file).unwrap();
        assert!(!file.exists());
        // Gone already: nothing to do.
        Record::default().save(&file).unwrap();
        assert_eq!(Record::parse("nonsense\nvolume=x\n"), Record::default());
    }

    #[tokio::test]
    async fn muted_then_frozen_and_back_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("background");
        let host = Fake::up(11);
        let bg = Background::new(Some(file.clone()));

        bg.set(&host, Level::Muted).await.unwrap();
        assert_eq!((level(&bg).as_str(), host.volume()), ("muted", 0));
        assert_eq!(host.calls(), ["volume 0"]);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "volume=11\n");
        // The same again asks Android nothing.
        bg.set(&host, Level::Muted).await.unwrap();
        assert!(host.calls().is_empty());

        bg.set(&host, Level::Frozen).await.unwrap();
        assert_eq!(
            (level(&bg).as_str(), host.state()),
            ("frozen", State::Frozen)
        );
        assert_eq!(host.calls(), ["freeze"]);

        bg.set(&host, Level::Off).await.unwrap();
        assert_eq!(level(&bg), "");
        assert_eq!(host.calls(), ["unfreeze", "volume 11"]);
        assert_eq!((host.state(), host.volume()), (State::Running, 11));
        assert!(!file.exists());
        // Off again: nothing.
        bg.set(&host, Level::Off).await.unwrap();
        assert!(host.calls().is_empty());
    }

    #[tokio::test]
    async fn from_frozen_back_to_muted_wakes_and_stays_silent() {
        let host = Fake::up(7);
        let bg = Background::new(None);
        bg.set(&host, Level::Muted).await.unwrap();
        bg.set(&host, Level::Frozen).await.unwrap();
        host.calls();
        bg.set(&host, Level::Muted).await.unwrap();
        assert_eq!(host.calls(), ["unfreeze"]);
        assert_eq!((level(&bg).as_str(), host.volume()), ("muted", 0));
        bg.set(&host, Level::Off).await.unwrap();
        assert_eq!(host.volume(), 7);
    }

    #[tokio::test]
    async fn a_silent_android_is_left_silent() {
        let host = Fake::up(0);
        let bg = Background::new(None);
        bg.set(&host, Level::Muted).await.unwrap();
        assert_eq!(level(&bg), "muted");
        bg.set(&host, Level::Off).await.unwrap();
        assert!(host.calls().is_empty());
        assert_eq!(host.volume(), 0);
    }

    #[tokio::test]
    async fn a_volume_the_user_changed_meanwhile_stays() {
        let host = Fake::up(9);
        let bg = Background::new(None);
        bg.set(&host, Level::Muted).await.unwrap();
        *host.volume.lock().unwrap() = 3;
        host.calls();
        bg.set(&host, Level::Off).await.unwrap();
        assert!(host.calls().is_empty());
        assert_eq!(host.volume(), 3);
    }

    #[tokio::test]
    async fn nothing_is_frozen_while_something_needs_android() {
        let host = Fake::up(5);
        let bg = Background::new(None);
        bg.set(&host, Level::Muted).await.unwrap();
        *host.busy.lock().unwrap() = Some("an app is being installed or removed".into());
        match bg.set(&host, Level::Frozen).await {
            Err(Error::Busy(why)) => assert!(why.contains("being installed"), "{why}"),
            other => panic!("{other:?}"),
        }
        // Still muted, still awake.
        assert_eq!(
            (level(&bg).as_str(), host.state()),
            ("muted", State::Running)
        );
        *host.busy.lock().unwrap() = None;
        bg.set(&host, Level::Frozen).await.unwrap();
        assert_eq!(host.state(), State::Frozen);

        // Nor while Android boots, nor is there anything to do without it.
        for (state, ready) in [(State::Running, false), (State::Starting, false)] {
            let host = Fake::new(state, ready, 5);
            let bg = Background::new(None);
            assert!(matches!(
                bg.set(&host, Level::Frozen).await,
                Err(Error::Busy(_))
            ));
            assert!(matches!(
                bg.set(&host, Level::Muted).await,
                Err(Error::NotRunning(_))
            ));
            assert!(host.calls().is_empty());
        }
        let host = Fake::new(State::Stopped, false, 5);
        assert!(matches!(
            Background::new(None).set(&host, Level::Frozen).await,
            Err(Error::NotRunning(_))
        ));
    }

    #[tokio::test]
    async fn freezing_needs_no_adb_and_muting_says_why_it_cant() {
        let host = Fake::up(5);
        let bg = Background::new(None);
        *host.no_adb.lock().unwrap() = Some(Error::Unavailable(
            "it needs adb (Android's platform tools)".into(),
        ));
        match bg.set(&host, Level::Muted).await {
            Err(Error::Unavailable(why)) => assert!(why.contains("adb"), "{why}"),
            other => panic!("{other:?}"),
        }
        assert_eq!(level(&bg), "");
        bg.set(&host, Level::Frozen).await.unwrap();
        assert_eq!(host.calls(), ["freeze"]);
        bg.set(&host, Level::Off).await.unwrap();
        assert_eq!(host.calls(), ["unfreeze"]);
        assert_eq!(host.volume(), 5);
    }

    #[tokio::test]
    async fn a_mute_android_may_not_have_taken_is_still_undone() {
        let host = Fake::up(8);
        let bg = Background::new(None);
        *host.deaf.lock().unwrap() = true;
        assert!(matches!(
            bg.set(&host, Level::Muted).await,
            Err(Error::Timeout(_))
        ));
        assert_eq!(level(&bg), "");
        // It did take it after all.
        *host.volume.lock().unwrap() = 0;
        *host.deaf.lock().unwrap() = false;
        host.calls();
        bg.set(&host, Level::Off).await.unwrap();
        assert_eq!(host.calls(), ["volume 8"]);
    }

    #[tokio::test]
    async fn an_android_asleep_by_itself_is_left_asleep_and_gets_its_volume_later() {
        let host = Fake::up(6);
        let bg = Background::new(None);
        bg.set(&host, Level::Muted).await.unwrap();
        // Its last window closed, and Android suspended.
        let st = host.set_state(State::Frozen);
        bg.settle(&host, &st).await;
        assert_eq!(level(&bg), "muted");
        // Frozen already: the level is taken, nothing is done.
        host.calls();
        bg.set(&host, Level::Frozen).await.unwrap();
        assert!(host.calls().is_empty());

        bg.set(&host, Level::Off).await.unwrap();
        assert!(host.calls().is_empty(), "not ours to wake");
        assert_eq!((host.state(), host.volume()), (State::Frozen, 0));
        // Something wakes it (a launch): the volume comes back then.
        let st = host.set_state(State::Running);
        bg.settle(&host, &st).await;
        assert_eq!(host.calls(), ["volume 6"]);
    }

    #[tokio::test]
    async fn android_stopping_ends_the_level_and_the_next_one_gets_its_volume() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("background");
        let host = Fake::up(12);
        let bg = Background::new(Some(file.clone()));
        bg.set(&host, Level::Muted).await.unwrap();
        bg.set(&host, Level::Frozen).await.unwrap();
        let st = host.set_state(State::Stopped);
        bg.settle(&host, &st).await;
        assert_eq!(level(&bg), "");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "volume=12\n");
        host.calls();

        // Booting: not yet. Ready: now.
        host.st.lock().unwrap().ready = false;
        let st = host.set_state(State::Running);
        bg.settle(&host, &st).await;
        assert!(host.calls().is_empty());
        host.st.lock().unwrap().ready = true;
        let st = host.set_state(State::Running);
        bg.settle(&host, &st).await;
        assert_eq!(host.calls(), ["volume 12"]);
        assert!(!file.exists());
    }

    #[tokio::test]
    async fn a_new_daemon_undoes_what_the_last_one_left() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("background");
        let host = Fake::up(10);
        {
            let bg = Background::new(Some(file.clone()));
            bg.set(&host, Level::Muted).await.unwrap();
            bg.set(&host, Level::Frozen).await.unwrap();
        }
        host.calls();
        let bg = Background::new(Some(file.clone()));
        assert_eq!(level(&bg), "");
        let st = host.status().await;
        bg.settle(&host, &st).await;
        assert_eq!(host.calls(), ["unfreeze", "volume 10"]);
        assert_eq!((host.state(), host.volume()), (State::Running, 10));
        assert!(!file.exists());
    }

    #[tokio::test]
    async fn a_change_that_woke_android_leaves_it_frozen_again() {
        let host = Fake::up(4);
        let bg = Background::new(None);
        bg.set(&host, Level::Frozen).await.unwrap();
        // An install unfroze it for itself, and is done.
        host.set_state(State::Running);
        host.calls();
        *host.busy.lock().unwrap() = Some("a store is being installed".into());
        bg.resume(&host).await;
        assert!(host.calls().is_empty(), "another change still runs");
        *host.busy.lock().unwrap() = None;
        bg.resume(&host).await;
        assert_eq!(host.calls(), ["freeze"]);
        // Not while the level is anything else.
        bg.set(&host, Level::Off).await.unwrap();
        host.calls();
        bg.resume(&host).await;
        assert!(host.calls().is_empty());
    }
}
