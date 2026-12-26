use super::*;
use eu4_harmony_core_world::player::Player;
use eu4_harmony_core_world::Tag;
use std::fmt;
use std::num::NonZeroU64;
use std::sync::Arc;
/// Maximum byte length of a single [`ContentKey`].
pub const MAX_CONTENT_KEY_BYTES: usize = MAX_SCRIPTED_NAME_LEN;

/// Numbered single-player session identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionId(NonZeroU64);

impl SessionId {
    pub const FIRST: Self = match NonZeroU64::new(1) {
        Some(v) => Self(v),
        None => unreachable!(),
    };

    pub const fn new(raw: u64) -> Option<Self> {
        match NonZeroU64::new(raw) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }

    pub const fn get(self) -> u64 {
        self.0.get()
    }

    #[must_use]
    pub const fn next(self) -> Self {
        let next = self.0.get().saturating_add(1);
        match NonZeroU64::new(next) {
            Some(v) => Self(v),
            None => Self::FIRST,
        }
    }
}

/// Monotonically increasing world incarnation counter.
///
/// Advances on every world reset (including within a session), in-game load,
/// idler replacement, or shutdown, even when native `CWorld` or `CSession`
/// addresses are reused.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WorldIncarnation(u64);

impl WorldIncarnation {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }

    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

/// Who is viewing the session, distinguishing normal country play from observe
/// mode and its optional country in view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Viewer {
    /// Playing as a specific country.
    Player(Tag),
    /// Observe mode, optionally with one country in view.
    Observe { session_sender: Tag, country_in_view: Option<Tag> },
}

impl std::hash::Hash for Viewer {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        match self {
            Self::Player(tag) => {
                0u8.hash(state);
                tag.0.hash(state);
            }
            Self::Observe { session_sender, country_in_view } => {
                1u8.hash(state);
                session_sender.0.hash(state);
                country_in_view.map(|t| t.0).hash(state);
            }
        }
    }
}

impl Viewer {
    pub const fn from_player(player: Player) -> Self {
        match player {
            Player::Plays(tag) => Self::Player(tag),
            Player::Observes { own, in_view } => Self::Observe { session_sender: own, country_in_view: in_view },
        }
    }
    pub fn from_tags(sender: Tag, in_view: Tag) -> Self {
        if sender.kind() == eu4_harmony_core_world::NativeWorld::OBSERVE {
            Self::Observe { session_sender: sender, country_in_view: in_view.normal().then_some(in_view) }
        } else {
            Self::Player(sender)
        }
    }
    pub const fn sender_tag(self) -> Tag {
        match self {
            Self::Player(tag) => tag,
            Self::Observe { session_sender, .. } => session_sender,
        }
    }
    pub const fn seen_as(self) -> Tag {
        match self.country_in_view() {
            Some(tag) => tag,
            None => self.sender_tag(),
        }
    }

    /// The country in whose name interface actions act: the player's country,
    /// or the country in view during observe mode when valid.
    pub fn acting_country(self) -> Option<Tag> {
        match self {
            Self::Player(tag) => tag.normal().then_some(tag),
            Self::Observe { country_in_view, .. } => country_in_view.filter(|t| t.normal()),
        }
    }

    pub const fn is_observing(self) -> bool {
        matches!(self, Self::Observe { .. })
    }

    pub const fn country_in_view(self) -> Option<Tag> {
        match self {
            Self::Player(_) => None,
            Self::Observe { country_in_view, .. } => country_in_view,
        }
    }
}

/// Monotonically increasing serial bumped on every viewer switch so switching
/// away and back still invalidates visibility, bindings, and unposted inputs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ViewerSerial(u64);

impl ViewerSerial {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }

    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

/// Completed simulation world revision.
///
/// Advances after initial installation and after each completed write batch.
/// Completing a pure-read demand produces a new publication at the same `Revision`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Revision(u64);

impl Revision {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }

    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

/// Advances with each publication, including pure-read completions at the
/// same [`Revision`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PublicationSeq(u64);

impl PublicationSeq {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }

    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

/// Graphics device generation counter, incremented on Direct3D 9 `Reset` to
/// revoke device resources without revoking same-world simulation state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeviceGeneration(u64);

impl DeviceGeneration {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }

    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

/// Monotonic binding revocation epoch advanced whenever readers, presses, and
/// bindings are revoked across the session (world reset, in-game load, idler
/// switch, viewer switch, or shutdown).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BindingEpoch(u64);

impl BindingEpoch {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }

    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

/// Provenance root of an immutable [`Publication`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PublicationRoot {
    pub session: SessionId,
    pub incarnation: WorldIncarnation,
    pub viewer: Viewer,
    pub viewer_serial: ViewerSerial,
    pub revision: Revision,
}

impl PublicationRoot {
    /// Checks whether two roots belong to the exact same session, world
    /// incarnation, viewer, and viewer serial (allowing different revisions).
    pub fn same_context(&self, other: &Self) -> bool {
        self.session == other.session && self.incarnation == other.incarnation && self.viewer == other.viewer && self.viewer_serial == other.viewer_serial
    }

    /// Checks whether a pinned hover root may be accepted for presentation when
    /// simulation may already have advanced, requiring matching session,
    /// incarnation, viewer, viewer serial, intent, binding, and that the GUI
    /// has not displayed a newer revision.
    pub fn accepts_pinned_hover(
        &self,
        active: &WorldContext,
        displayed_revision: Option<Revision>,
        expected_intent: IntentSerial,
        current_intent: IntentSerial,
        expected_binding: BindingLifetime,
        current_binding: BindingLifetime,
    ) -> bool {
        self.session == active.session
            && self.incarnation == active.incarnation
            && self.viewer == active.viewer
            && self.viewer_serial == active.viewer_serial
            && expected_intent == current_intent
            && expected_binding == current_binding
            && displayed_revision.is_none_or(|shown| shown <= self.revision)
    }
}

/// Active world context installed on the publication bus.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WorldContext {
    pub session: SessionId,
    pub incarnation: WorldIncarnation,
    pub viewer: Viewer,
    pub viewer_serial: ViewerSerial,
    pub revision: Revision,
}

impl WorldContext {
    pub const fn root(&self) -> PublicationRoot {
        PublicationRoot {
            session: self.session,
            incarnation: self.incarnation,
            viewer: self.viewer,
            viewer_serial: self.viewer_serial,
            revision: self.revision,
        }
    }
}

/// Monotonically issued lifetime identifier of one bound host window or element
/// instance. Rebinding an element at the same memory address issues a distinct
/// `BindingLifetime`, invalidating in-progress presses in O(1) without bounded
/// blacklist wraparound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct BindingLifetime(u64);

impl BindingLifetime {
    pub const NONE: Self = Self(0);
    pub const fn is_none(self) -> bool {
        self.0 == 0
    }
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Serial number identifying one pure-read or hover intent on the GUI thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IntentSerial(u64);

impl IntentSerial {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Serial number identifying one logical ordered input attempt from the GUI.
///
/// Retrying the same [`InputSerial`] is rejected as [`SubmitRefusal::Duplicate`],
/// whereas distinct native repeat clicks issue distinct [`InputSerial`] values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct InputSerial(u64);

impl InputSerial {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Stable identifier of a hovered target on the GUI thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HoverTargetId(u64);

impl HoverTargetId {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Sequenced pause hold reserved when a window must hold play.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WindowHoldId(u64);

impl WindowHoldId {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Stamp captured on button press and re-verified on release and submission so
/// world resets, in-game loads, viewer switches, or control rebinds invalidate
/// in-progress presses even at the same memory address.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PressStamp {
    pub session: SessionId,
    pub incarnation: WorldIncarnation,
    pub viewer_serial: ViewerSerial,
    pub binding_epoch: BindingEpoch,
    pub binding: BindingLifetime,
}

/// Bitmask of simulation-invalidated interface domains in [`WritebackKind::DirtyFlags`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DirtyDomainFlags(u64);

impl DirtyDomainFlags {
    pub const fn from_bits(bits: u64) -> Self {
        Self(bits)
    }

    pub const fn bits(self) -> u64 {
        self.0
    }
}

/// A validated name preserving the exact game text used for lookup.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContentKey(Arc<ScriptedControlName>);
impl ContentKey {
    pub fn from_bytes(bytes: impl AsRef<[u8]>) -> Result<Self, ScriptedNameError> {
        ScriptedControlName::try_from_bytes(bytes).map(Arc::new).map(Self)
    }
    pub fn new(key: impl AsRef<str>) -> Result<Self, ScriptedNameError> {
        ScriptedControlName::try_from_str(key.as_ref()).map(Arc::new).map(Self)
    }
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }
    pub fn byte_len(&self) -> usize {
        self.0.byte_len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn to_scripted_name(&self) -> ScriptedControlName {
        self.0.as_ref().clone()
    }
}
impl From<ContentKey> for ScriptedControlName {
    fn from(key: ContentKey) -> Self {
        Arc::unwrap_or_clone(key.0)
    }
}
impl TryFrom<ScriptedControlName> for ContentKey {
    type Error = ScriptedNameError;
    fn try_from(name: ScriptedControlName) -> Result<Self, Self::Error> {
        name.checked().map(Arc::new).map(Self)
    }
}
impl AsRef<[u8]> for ContentKey {
    fn as_ref(&self) -> &[u8] {
        self.as_bytes()
    }
}
impl fmt::Display for ContentKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}
