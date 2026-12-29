// Loader only: BepInEx needs a .NET plugin, the mod itself is native/smokescreen.dll. Copyright (C) 2026 DaUnknown-0, GPL-3.0-or-later.
using System;
using System.Collections.Generic;
using BepInEx;
using BepInEx.Configuration;
using UnityEngine;

namespace UnknownsSmokescreen;

/// <summary>When the stream window runs. The names stand in the settings file.</summary>
public enum ActivationMode { StreamerMode, Always, Off }

[BepInPlugin(Guid, Name, Version)]
[BepInDependency("me.eisbison.theotherroles")]
[BepInProcess("Among Us.exe")]
public class SmokescreenPlugin : TorRust.RustPlugin
{
    public const string Guid = "com.daunknown.smokescreen", Name = "Unknown's Smokescreen", Version = "1.1.0";
    private static ConfigEntry<ActivationMode> activation;
    private static ConfigFile file;

    protected override string Native => "smokescreen";
    public override void Load()
    {
        file = Config;
        // The entry of the Mod Manager of Forgotten Fixes: without a switch, this mod has its own.
        AppDomain.CurrentDomain.SetData("ModManager.RegisteredMod." + Guid, new Dictionary<string, object> {
            { "Guid", Guid }, { "Name", Name }, { "Version", typeof(SmokescreenPlugin).Assembly.GetName().Version }, { "RepositoryOwner", "DaUnknown-0" }, { "RepositoryName", "UnknownsSmokescreen" },
            { "ButtonColor", new Color(0.62f, 0.66f, 0.72f) }, { "RuntimeEnabled", true },
        });
        base.Load();
    }

    /// An entry with an enum of this mod, so the file keeps its comments. `known`: the file had the key already, else the two switches of 1.0.0
    /// decide. Returns what they were, for the log.
    public static string BindActivation(bool known)
    {
        var enabled = file.Bind("General", "Enabled", true, "Obsolete (1.0.0).");
        var streamer = file.Bind("General", "OnlyInStreamerMode", true, "Obsolete (1.0.0).");
        activation = file.Bind("General", "Activation", ActivationMode.StreamerMode,
            "When the stream window runs. StreamerMode: only while the game's Streamer Mode is on (Settings > Gameplay). " +
            "Always: always. Off: never (no stream window, no extra cost).");
        if (!known) activation.Value = !enabled.Value ? ActivationMode.Off : !streamer.Value ? ActivationMode.Always : ActivationMode.StreamerMode;
        file.Remove(enabled.Definition);
        file.Remove(streamer.Definition);
        return $"Enabled={enabled.Value}, OnlyInStreamerMode={streamer.Value}";
    }
    public static int Activation() => (int)activation.Value;
    public static void SetActivation(int v) => activation.Value = (ActivationMode)v;
    public static string KeyName(int key) => ((KeyCode)key).ToString();
}
