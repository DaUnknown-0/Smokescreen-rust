// Members of other .NET mods for the native part, looked up by name: none of these mods has to be there. Copyright (C) 2026 DaUnknown-0, GPL-3.0-or-later.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using HarmonyLib;
using UnityEngine;

namespace UnknownsSmokescreen;

public static unsafe class Foreign
{
    private static readonly List<Func<bool>> asks = new();
    private static readonly List<Func<object>> fields = new();
    private static readonly Dictionary<Type, FieldInfo[]> members = new();

    public static bool Loaded(string assembly) => AppDomain.CurrentDomain.GetAssemblies().Any(a => a.GetName().Name == assembly);

    // AccessTools.TypeByName reads the type lists of all assemblies, the generated ones too: that would be a stutter.
    private static Type Find(string name)
    {
        foreach (var a in AppDomain.CurrentDomain.GetAssemblies())
            if (!a.IsDynamic) try { if (a.GetType(name, false) is Type t) return t; } catch { }
        return null;
    }
    public static bool HasType(string name) => Find(name) != null;

    private static Func<string, bool> Offer(string ns) => AppDomain.CurrentDomain.GetData(ns + ".Ask") as Func<string, bool>;
    public static bool Answers(string ns) => Offer(ns) != null;

    public static int Field(string type, string name)
    {
        var f = Find(type) is Type t ? AccessTools.Field(t, name) : null;
        if (f == null || !f.IsStatic) return -1;
        if (f.FieldType.IsValueType) fields.Add(() => f.GetValue(null));
        else { var read = AccessTools.StaticFieldRefAccess<object>(f); fields.Add(() => read()); }
        return fields.Count - 1;
    }

    /// A static method without arguments that returns bool, or a static PlayerControl field (is it the local player?).
    public static int Ask(string type, string name)
    {
        int dot = type.IndexOf('.');
        var t = Find(type);
        if (t == null)
        {
            if (Offer(type[..dot]) is not { } offer) return -1;
            string question = type[(dot + 1)..] + "." + name;
            asks.Add(() => offer(question));
        }
        else if (AccessTools.Method(t, name, Type.EmptyTypes) is { IsStatic: true } m && m.ReturnType == typeof(bool)) asks.Add((Func<bool>)m.CreateDelegate(typeof(Func<bool>)));
        else if (AccessTools.Field(t, name) is { IsStatic: true } f && typeof(PlayerControl).IsAssignableFrom(f.FieldType))
        {
            var read = AccessTools.StaticFieldRefAccess<object>(f);
            asks.Add(() => read() is PlayerControl p && p && PlayerControl.LocalPlayer is { } me && me && p.PlayerId == me.PlayerId);
        }
        else return -1;
        return asks.Count - 1;
    }
    public static bool Answer(int i) { try { return asks[i](); } catch { return true; } }

    private static IntPtr* to;
    private static int room, count;
    public static int Values(int indices, int n, int buffer, int capacity)
    {
        to = (IntPtr*)buffer; room = capacity; count = 0;
        for (int i = 0; i < n; i++) { object v; try { v = fields[((int*)indices)[i]](); } catch { continue; } Collect(v, 0); }
        return count;
    }
    private static void Put(UnityEngine.Object o) { IntPtr p; try { p = o.Pointer; } catch { return; } if (count < room) to[count] = p; count++; }
    private static void Collect(object v, int depth)
    {
        switch (v)
        {
            case null: case string: return;
            case GameObject or Component: Put((UnityEngine.Object)v); return;
            case IDictionary d: foreach (var x in d.Values) Collect(x, depth + 1); return;
            case IEnumerable l: foreach (var x in l) Collect(x, depth + 1); return;
        }
        if (depth > 2) return;
        var t = v.GetType();
        if (t.IsPrimitive || t.IsEnum) return;
        if (!members.TryGetValue(t, out var found))
            members[t] = found = t.GetFields(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic).Where(f => Shows(f.FieldType) || f.FieldType.IsArray && typeof(Component).IsAssignableFrom(f.FieldType.GetElementType())).ToArray();
        foreach (var f in found) { object x; try { x = f.GetValue(v); } catch { continue; } Collect(x, depth + 1); }
    }
    private static bool Shows(Type t) => typeof(GameObject).IsAssignableFrom(t) || typeof(Component).IsAssignableFrom(t);

    // Werewolf night of Unknown's Collection: the radius of the torch every Crewmate carries
    private static Func<ShipStatus, float> torch;
    public static bool FindTorch()
    {
        var m = Find("UnknownsCollection.Werewolf") is Type t ? AccessTools.Method(t, "TorchRadius", new[] { typeof(ShipStatus) }) : null;
        if (m is { IsStatic: true } && m.ReturnType == typeof(float)) torch = (Func<ShipStatus, float>)m.CreateDelegate(typeof(Func<ShipStatus, float>));
        else if (AppDomain.CurrentDomain.GetData("UnknownsCollection.TorchRadius") is Func<float> offer) torch = _ => offer();
        return torch != null;
    }
    public static float Torch(ShipStatus ship) => torch(ship);

    // The ghost of the haunted killer: a field in a private object of Unknown's Halloween
    private static AccessTools.FieldRef<object> scare;
    private static FieldInfo ghost;
    public static bool FindGhost()
    {
        var f = Find("UnknownsHalloween.HwHauntedKiller") is Type t ? AccessTools.Field(t, "scare") : null;
        ghost = f != null ? AccessTools.Field(f.FieldType, "Go") : null;
        if (ghost != null) scare = AccessTools.StaticFieldRefAccess<object>(f);
        return scare != null;
    }
    public static GameObject Ghost() => scare() is { } now ? ghost.GetValue(now) as GameObject : null;

    // Forgotten Fixes in C#: its two boards stand in a field of their class. Asking the scene for them by name costs a search.
    private static readonly List<(Func<object> owner, AccessTools.FieldRef<object, GameObject> root)> boards = new();
    public static int Board(string type, string field)
    {
        var t = Find(type);
        if (t == null || AccessTools.PropertyGetter(t, "Instance") is not { IsStatic: true } get || AccessTools.Field(t, field) is not { } f || f.FieldType != typeof(GameObject)) return -1;
        boards.Add(((Func<object>)get.CreateDelegate(typeof(Func<object>)), AccessTools.FieldRefAccess<object, GameObject>(f)));
        return boards.Count - 1;
    }
    public static GameObject BoardShown(int i) => boards[i].owner() is { } o ? boards[i].root(o) : null;

    /// Does the updater of Host Tools hold notes of a waiting update? -1: there is no such updater.
    private static Func<int> notes;
    public static int HostNotes()
    {
        if (notes == null)
        {
            var t = Find("HostFixPlugin.HostFixUpdater");
            var instance = t == null ? null : AccessTools.Property(t, "Instance");
            var waiting = t == null ? null : AccessTools.Method(t, "HasUpdate", Type.EmptyTypes);
            var text = t == null ? null : AccessTools.Method(t, "GetReleaseNotes", Type.EmptyTypes);
            notes = instance == null || waiting == null || text == null ? () => -1
                : () => instance.GetValue(null) is { } u && waiting.Invoke(u, null) is true && text.Invoke(u, null) is string s && s.Trim().Length > 0 ? 1 : 0;
        }
        return notes();
    }

    // Nightfall: its picture as a Crewmate without a role would see it (contract: AppDomain "Nightfall.PublicPicture")
    private static Func<float, float[], Func<Renderer, bool>, Texture> Picture => AppDomain.CurrentDomain.GetData("Nightfall.PublicPicture") as Func<float, float[], Func<Renderer, bool>, Texture>;
    private static readonly float[] glove = new float[3];
    private static delegate* unmanaged[Stdcall]<IntPtr, int> hidden;
    private static readonly Func<Renderer, bool> isHidden = r => hidden(r.Pointer) != 0;
    public static bool NightfallOffers() => Picture != null;
    public static Texture NightfallPicture(float radius, int suit, int ask)
    {
        hidden = (delegate* unmanaged[Stdcall]<IntPtr, int>)ask;
        for (int i = 0; suit != 0 && i < 3; i++) glove[i] = ((float*)suit)[i];
        return Picture(radius, suit == 0 ? null : glove, isHidden);
    }
    /// Nightfall without a public picture of its own: the culling mask of the game camera without the 3D view. int.MinValue: unknown.
    public static int NightfallMask() => Find("Nightfall.NightfallView") is Type t && AccessTools.Field(t, "savedCullingMask")?.GetValue(null) is int m ? m : int.MinValue;
}
