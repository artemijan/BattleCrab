#!/usr/bin/env python3
"""Regenerate `crates/gameserver/src/game_loop/quests/listener_order.rs`:
each Java script's listener types in registration order, which is the order
`Quest.getListeners()` walks (a `PriorityBlockingQueue` of equal-priority
listeners keeps insertion order) and so the order `//quest_info` prints them.

Reads the Java scripts the dist ships (`dist/game/data/scripts`, the
368d1d560b0 sources). Run from the repo root:

    python3 crates/tools/scripts/quest_listener_order.py > \
        crates/gameserver/src/game_loop/quests/listener_order.rs

Registration order: annotation listeners first (`Quest`'s constructor runs
`initializeAnnotationListeners` before the subclass body; annotated methods
in declaration order), then the constructors of script superclasses, then the
script's own constructor, each in text order. Only scripts whose order, over
the types the port lists, differs from the port's fixed order are emitted.
"""
import re

import os

ROOT = os.environ.get("L2J_DIST", "dist/game/") + "data/scripts/"

# The port's fixed order (`quests::npc_listeners`, then `//quest_info`'s
# other listeners); a script missing from the table lists its types in this
# order.
PORT_ORDER = [
    "ON_NPC_QUEST_START", "ON_NPC_TALK", "ON_NPC_FIRST_TALK", "ON_ATTACKABLE_KILL",
    "ON_ATTACKABLE_ATTACK", "ON_NPC_SPAWN", "ON_NPC_SKILL_SEE", "ON_NPC_SKILL_FINISHED",
    "ON_ATTACKABLE_AGGRO_RANGE_ENTER", "ON_NPC_HATE", "ON_PLAYER_SUMMON_SPAWN",
    "ON_CREATURE_SEE", "ON_TRAP_ACTION", "ON_NPC_MOVE_FINISHED", "ON_NPC_MOVE_NODE_ARRIVED",
    "ON_NPC_MOVE_ROUTE_FINISHED", "ON_NPC_MENU_SELECT", "ON_CREATURE_DEATH",
    "ON_CREATURE_DAMAGE_RECEIVED", "ON_CREATURE_ZONE_ENTER", "ON_CREATURE_ZONE_EXIT",
    "ON_INSTANCE_ENTER", "ON_INSTANCE_LEAVE", "ON_ITEM_TALK",
]

METHOD_TYPE = {
    "addStartNpc": "ON_NPC_QUEST_START",
    "setNpcQuestStartId": "ON_NPC_QUEST_START",
    "addTalkId": "ON_NPC_TALK",
    "setNpcTalkId": "ON_NPC_TALK",
    "addFirstTalkId": "ON_NPC_FIRST_TALK",
    "setNpcFirstTalkId": "ON_NPC_FIRST_TALK",
    "addKillId": "ON_ATTACKABLE_KILL",
    "setAttackableKillId": "ON_ATTACKABLE_KILL",
    "addAttackId": "ON_ATTACKABLE_ATTACK",
    "setAttackableAttackId": "ON_ATTACKABLE_ATTACK",
    "addSpawnId": "ON_NPC_SPAWN",
    "setNpcSpawnId": "ON_NPC_SPAWN",
    "addSkillSeeId": "ON_NPC_SKILL_SEE",
    "setNpcSkillSeeId": "ON_NPC_SKILL_SEE",
    "addSpellFinishedId": "ON_NPC_SKILL_FINISHED",
    "setNpcSkillFinishedId": "ON_NPC_SKILL_FINISHED",
    "addAggroRangeEnterId": "ON_ATTACKABLE_AGGRO_RANGE_ENTER",
    "setAttackableAggroRangeEnterId": "ON_ATTACKABLE_AGGRO_RANGE_ENTER",
    "addNpcHateId": "ON_NPC_HATE",
    "setNpcHateId": "ON_NPC_HATE",
    "addCanSeeMeId": "ON_NPC_HATE",
    "addSummonSpawnId": "ON_PLAYER_SUMMON_SPAWN",
    "setPlayerSummonSpawnId": "ON_PLAYER_SUMMON_SPAWN",
    "addCreatureSeeId": "ON_CREATURE_SEE",
    "setCreatureSeeId": "ON_CREATURE_SEE",
    "addTrapActionId": "ON_TRAP_ACTION",
    "setTrapActionId": "ON_TRAP_ACTION",
    "addMoveFinishedId": "ON_NPC_MOVE_FINISHED",
    "setNpcMoveFinishedId": "ON_NPC_MOVE_FINISHED",
    "addNodeArrivedId": "ON_NPC_MOVE_NODE_ARRIVED",
    "setNpcMoveNodeArrivedId": "ON_NPC_MOVE_NODE_ARRIVED",
    "addRouteFinishedId": "ON_NPC_MOVE_ROUTE_FINISHED",
    "setNpcMoveRouteFinishedId": "ON_NPC_MOVE_ROUTE_FINISHED",
    "addCreatureKillId": "ON_CREATURE_DEATH",
    "setCreatureKillId": "ON_CREATURE_DEATH",
    "addEnterZoneId": "ON_CREATURE_ZONE_ENTER",
    "setCreatureZoneEnterId": "ON_CREATURE_ZONE_ENTER",
    "addExitZoneId": "ON_CREATURE_ZONE_EXIT",
    "setCreatureZoneExitId": "ON_CREATURE_ZONE_EXIT",
    "addInstanceEnterId": "ON_INSTANCE_ENTER",
    "setInstanceEnterId": "ON_INSTANCE_ENTER",
    "addInstanceLeaveId": "ON_INSTANCE_LEAVE",
    "setInstanceLeaveId": "ON_INSTANCE_LEAVE",
    "addItemTalkId": "ON_ITEM_TALK",
    "setItemTalkId": "ON_ITEM_TALK",
    "addDespawnId": "ON_NPC_DESPAWN",
    "addEventReceivedId": "ON_NPC_EVENT_RECEIVED",
    "addTeleportId": "ON_NPC_TELEPORT",
    "addFactionCallId": "ON_ATTACKABLE_FACTION_CALL",
    "addAcquireSkillId": "ON_PLAYER_SKILL_LEARN",
    "addSummonTalkId": "ON_PLAYER_SUMMON_TALK",
    "addItemBypassEventId": "ON_ITEM_BYPASS_EVENT",
    "addInstanceCreatedId": "ON_INSTANCE_CREATED",
    "addInstanceDestroyId": "ON_INSTANCE_DESTROY",
    "addOlympiadMatchFinishId": "ON_OLYMPIAD_MATCH_RESULT",
}

CALL_RE = re.compile(r"\b(" + "|".join(sorted(METHOD_TYPE, key=len, reverse=True)) + r")\s*\(|\bEventType\.(ON_[A-Z_]+)")


def strip_comments(src):
    src = re.sub(r"/\*.*?\*/", " ", src, flags=re.S)
    src = re.sub(r"//[^\n]*", " ", src)
    src = re.sub(r'"(?:\\.|[^"\\])*"', '""', src)
    return src


def block_at(src, open_idx):
    depth = 0
    for i in range(open_idx, len(src)):
        c = src[i]
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                return src[open_idx : i + 1]
    return src[open_idx:]


def main():
    files = []
    for root, _, names in os.walk(ROOT):
        files += [os.path.join(root, n) for n in names if n.endswith(".java")]
    srcs = {}
    by_class = {}
    for f in files:
        with open(f, encoding="utf-8") as fh:
            s = strip_comments(fh.read())
        rel = f[len(ROOT) : -len(".java")]
        cls = rel.rsplit("/", 1)[-1]
        srcs[rel] = s
        by_class.setdefault(cls, []).append(rel)

    def parent_of(rel):
        cls = rel.rsplit("/", 1)[-1]
        m = re.search(r"\bclass\s+" + re.escape(cls) + r"\b[^{]*?\bextends\s+(\w+)", srcs[rel])
        if not m:
            return None
        p = m.group(1)
        cands = by_class.get(p, [])
        if not cands:
            return None
        # Prefer the same package.
        pkg = rel.rsplit("/", 1)[0]
        for c in cands:
            if c.rsplit("/", 1)[0] == pkg:
                return c
        return cands[0] if len(cands) == 1 else None

    def annotations(rel):
        return re.findall(r"@RegisterEvent\s*\(\s*EventType\.(ON_[A-Z_]+)\s*\)", srcs[rel])

    def ctor_calls(rel):
        s = srcs[rel]
        cls = rel.rsplit("/", 1)[-1]
        out = []
        # Constructors: `<mods> Cls(...) {` not preceded by `new `.
        for m in re.finditer(r"(?<!new )(?<![\w.])" + re.escape(cls) + r"\s*\([^;{)]*\)\s*(?:throws[^{]*)?\{", s):
            pre = s[max(0, m.start() - 20) : m.start()]
            if re.search(r"\bnew\s+$", pre):
                continue
            body = block_at(s, m.end() - 1)
            for c in CALL_RE.finditer(body):
                out.append(METHOD_TYPE[c.group(1)] if c.group(1) else c.group(2))
        return out

    def order(rel, seen=None):
        seen = seen or set()
        if rel in seen:
            return []
        seen.add(rel)
        # Annotation listeners: Quest's constructor, before any subclass body.
        types = list(annotations(rel))
        chain = []
        p = parent_of(rel)
        while p and p not in seen:
            seen.add(p)
            chain.append(p)
            p = parent_of(p)
        for anc in chain:
            types = annotations(anc) + types
        for anc in reversed(chain):
            types += ctor_calls(anc)
        types += ctor_calls(rel)
        firsts = []
        for t in types:
            if t not in firsts:
                firsts.append(t)
        return firsts

    rows = []
    for rel in sorted(srcs):
        known = [t for t in order(rel) if t in PORT_ORDER]
        if known != sorted(known, key=PORT_ORDER.index):
            rows.append((rel, known))
    print("//! Generated by `crates/tools/scripts/quest_listener_order.py` from the")
    print("//! Java scripts in `dist/game/data/scripts` (368d1d560b0); do not edit.")
    print("//!")
    print("//! Each script's listener types in Java's registration order, for the")
    print("//! scripts where that order differs from `//quest_info`'s fixed one. Keyed")
    print("//! by the script's path under `data/scripts` (`getPath()` + class name),")
    print("//! sorted for a binary search.")
    print()
    print("#[rustfmt::skip]")
    print("pub(crate) const JAVA_LISTENER_ORDER: &[(&str, &[&str])] = &[")
    for rel, known in rows:
        types = ", ".join(f'"{t}"' for t in known)
        print(f'    ("{rel}", &[{types}]),')
    print("];")


if __name__ == "__main__":
    main()
