//! What the rules ask of The Other Roles, read in one call per pass.
use game::*;

il2::statics! {
    pub struct Statics {
        the_ninja: PlayerControl = "TheOtherRoles.Ninja.ninja",
        ninja_gone: i32 = "TheOtherRoles.Ninja.isInvisble",
        morphling: PlayerControl = "TheOtherRoles.Morphling.morphling",
        camouflage_timer: f32 = "TheOtherRoles.Camouflager.camouflageTimer",
        hacker: PlayerControl = "TheOtherRoles.Hacker.hacker",
        hacker_vitals: Minigame = "TheOtherRoles.Hacker.vitals",
        hacker_log: Minigame = "TheOtherRoles.Hacker.doorLog",
        hacker_timer: f32 = "TheOtherRoles.Hacker.hackerTimer",
        security_guard: PlayerControl = "TheOtherRoles.SecurityGuard.securityGuard",
        security_cameras: Minigame = "TheOtherRoles.SecurityGuard.minigame",
        footprints: Component = "TheOtherRoles.Objects.FootprintHolder._instance",
        medium: PlayerControl = "TheOtherRoles.Medium.medium",
        medium_souls: i32 = "TheOtherRoles.Medium.souls#",
        seer: PlayerControl = "TheOtherRoles.Seer.seer",
        trapper: PlayerControl = "TheOtherRoles.Trapper.trapper",
        bomber: PlayerControl = "TheOtherRoles.Bomber.bomber",
        bomb_active: i32 = "TheOtherRoles.Bomber.isActive",
        yoyo: PlayerControl = "TheOtherRoles.Yoyo.yoyo",
        portalmaker: PlayerControl = "TheOtherRoles.TheOtherRoles+Portalmaker.portalmaker",
        trickster: PlayerControl = "TheOtherRoles.Trickster.trickster",
        lights_out_timer: f32 = "TheOtherRoles.Trickster.lightsOutTimer",
        lights_out_duration: f32 = "TheOtherRoles.Trickster.lightsOutDuration",
        bounty_text: TextMeshPro = "TheOtherRoles.BountyHunter.cooldownText",
        danger_meter: GameObject = "TheOtherRoles.Tracker.DangerMeterParent",
        hide_names: i32 = "TheOtherRoles.TORMapOptions.hidePlayerNames",
        ghosts_see_votes: i32 = "TheOtherRoles.TORMapOptions.ghostsSeeVotes",
        new_cameras: i32 = "TheOtherRoles.TORMapOptions.camerasToAdd#",
        icons: i32 = "TheOtherRoles.TORMapOptions.playerIcons#",
        boxes: i32 = "TheOtherRoles.Objects.JackInTheBox.AllJackInTheBoxes#",
        boxes_are_vents: i32 = "TheOtherRoles.Objects.JackInTheBox.boxesConvertedToVents",
        silhouettes: i32 = "TheOtherRoles.Objects.Silhouette.silhouettes#",
        traps: i32 = "TheOtherRoles.Objects.Trap.traps#",
        buttons: i32 = "TheOtherRoles.Objects.CustomButton.buttons#",
        drafting: i32 = "TheOtherRoles.Modules.RoleDraft.isRunning",
        draft_feed: TextMeshPro = "TheOtherRoles.Modules.RoleDraft.feedText",
        meeting_extra: TextMeshPro = "TheOtherRoles.Patches.MeetingHudPatch.meetingExtraButtonText",
        summary_text: TextMeshPro = "TheOtherRoles.HudManagerUpdate.summaryTMP",
        settings_back: GameObject = "TheOtherRoles.HudManagerUpdate.settingsBackground",
        summary_back: GameObject = "TheOtherRoles.HudManagerUpdate.summaryBackground",
    }
}
#[derive(Clone, Copy)]
pub struct Tor { now: Statics, me: Option<u8>, pub i_am_dead: bool, pub ninja: PlayerControl }
impl core::ops::Deref for Tor { type Target = Statics; fn deref(&self) -> &Statics { &self.now } }
impl Tor {
    pub fn read(me: Option<PlayerControl>, i_am_dead: bool) -> Tor { let now = Statics::read(); Tor { ninja: now.the_ninja, now, me: me.map(|p| p.PlayerId()), i_am_dead } }
    /// Is this the local player?
    pub fn is(&self, p: PlayerControl) -> bool { p.alive() && Some(p.PlayerId()) == self.me }
    pub fn ninja_invisible(&self) -> bool { self.ninja_gone != 0 }
}
