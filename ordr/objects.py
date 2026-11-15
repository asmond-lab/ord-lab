from __future__ import annotations

import struct
from pathlib import Path

UNPACK = Path(__file__).resolve().parents[1] / "waves" / "ordr-2331-rules" / "unpack"


def jass_rawcode(value: int) -> str:
    return value.to_bytes(4, "big").decode("latin1")


def read_round_unit_ids(script: bytes) -> dict[int, str]:
    text = script.decode("utf-8", errors="replace")
    found: dict[int, str] = {}
    idx = 0
    while True:
        at = text.find("set mv[", idx)
        if at < 0:
            break
        line = text[at:text.find("\n", at)]
        idx = at + 7
        if "=$" not in line:
            continue
        left, right = line.split("=", 1)
        round_number = int(left.split("[")[1].split("]")[0])
        found[round_number] = jass_rawcode(int(right.strip().lstrip("$"), 16))
    return found


def _read_string(data: bytes, pos: int) -> tuple[str, int]:
    end = data.find(b"\x00", pos)
    if end < 0:
        raise ValueError("unterminated w3u string")
    return data[pos:end].decode("latin1"), end + 1


def read_unit_fields(data: bytes) -> dict[str, dict[str, int | float | str]]:
    pos = 4
    units: dict[str, dict[str, int | float | str]] = {}
    for _table in range(2):
        count = struct.unpack_from("<I", data, pos)[0]
        pos += 4
        for _ in range(count):
            new_id = data[pos + 4:pos + 8].decode("latin1")
            pos += 8
            mods = struct.unpack_from("<I", data, pos)[0]
            pos += 4
            fields: dict[str, int | float | str] = {}
            for _mod in range(mods):
                field_id = data[pos:pos + 4].decode("latin1")
                field_type = struct.unpack_from("<I", data, pos + 4)[0]
                pos += 8
                if field_type == 0:
                    value: int | float | str = struct.unpack_from("<I", data, pos)[0]
                    pos += 4
                elif field_type in (1, 2):
                    value = struct.unpack_from("<f", data, pos)[0]
                    pos += 4
                elif field_type == 3:
                    value, pos = _read_string(data, pos)
                else:
                    raise ValueError(f"unknown w3u field type {field_type}")
                pos += 4
                fields[field_id] = value
            units[new_id] = fields
    if pos != len(data):
        raise ValueError(f"w3u parse stopped at {pos}, file is {len(data)}")
    return units


def read_boss_unit_ids(script: bytes) -> dict[int, str]:
    text = script.decode("utf-8", errors="replace")
    found: dict[int, str] = {}
    idx = 0
    while True:
        at = text.find("set hp[", idx)
        if at < 0:
            break
        line = text[at:text.find("\n", at)]
        idx = at + 7
        if "=$" not in line:
            continue
        left, right = line.split("=", 1)
        round_number = int(left.split("[")[1].split("]")[0])
        found[round_number] = jass_rawcode(int(right.strip().lstrip("$"), 16))
    return found


def _hit_points(units: dict[str, dict[str, int | float | str]], rawcode: str) -> int:
    hit_points = units[rawcode]["uhpm"]
    if not isinstance(hit_points, int):
        raise ValueError(f"{rawcode} uhpm is not an int")
    return hit_points


def spawn_hit_points(round_number: int, script: bytes, w3u: bytes) -> list[int]:
    if round_number <= 0:
        return []
    units = read_unit_fields(w3u)
    if round_number <= 50 and round_number % 10 == 0:
        return [_hit_points(units, read_boss_unit_ids(script)[round_number])]
    creep = _hit_points(units, read_round_unit_ids(script)[round_number])
    spawned = [creep] * 35
    if round_number > 50 and round_number % 5 == 0:
        spawned.insert(0, _hit_points(units, read_boss_unit_ids(script)[round_number]))
    return spawned


def round_unit_hp(round_number: int, script: bytes, w3u: bytes) -> tuple[str, int]:
    if round_number > 0 and (round_number % 10 == 0 or (round_number > 50 and round_number % 5 == 0)):
        rawcode = read_boss_unit_ids(script)[round_number]
    else:
        rawcode = read_round_unit_ids(script)[round_number]
    return rawcode, _hit_points(read_unit_fields(w3u), rawcode)


def unit_attack(rawcode: str, w3u: bytes) -> tuple[int, float]:
    fields = read_unit_fields(w3u)[rawcode]
    damage = fields["ua1b"]
    cooldown = fields["ua1c"]
    if not isinstance(damage, int) or not isinstance(cooldown, float):
        raise ValueError(f"{rawcode} attack fields are not int/float")
    return damage, cooldown


def unit_cost(rawcode: str, w3u: bytes) -> tuple[int, int]:
    fields = read_unit_fields(w3u)[rawcode]
    gold = fields["ugol"]
    lumber = fields["ulum"]
    if not isinstance(gold, int) or not isinstance(lumber, int):
        raise ValueError(f"{rawcode} cost fields are not ints")
    return gold, lumber


def load_unit_cost(rawcode: str) -> tuple[int, int]:
    return unit_cost(rawcode, (UNPACK / "war3map.w3u").read_bytes())


def load_gold_cost(rawcode: str) -> int:
    gold = read_unit_fields((UNPACK / "war3map.w3u").read_bytes())[rawcode]["ugol"]
    if not isinstance(gold, int):
        raise ValueError(f"{rawcode} ugol is not an int")
    return gold


def unit_range(rawcode: str, w3u: bytes) -> int:
    attack_range = read_unit_fields(w3u)[rawcode]["ua1r"]
    if not isinstance(attack_range, int):
        raise ValueError(f"{rawcode} ua1r is not an int")
    return attack_range


def unit_movespeed(rawcode: str, w3u: bytes) -> int:
    speed = read_unit_fields(w3u)[rawcode]["umvs"]
    if not isinstance(speed, int):
        raise ValueError(f"{rawcode} umvs is not an int")
    return speed


def load_unit_movespeed(rawcode: str) -> int:
    return unit_movespeed(rawcode, (UNPACK / "war3map.w3u").read_bytes())


def load_unit_range(rawcode: str) -> int:
    return unit_range(rawcode, (UNPACK / "war3map.w3u").read_bytes())


def load_unit_attack(rawcode: str) -> tuple[int, float]:
    return unit_attack(rawcode, (UNPACK / "war3map.w3u").read_bytes())


def load_round_unit_hp(round_number: int) -> tuple[str, int]:
    return round_unit_hp(
        round_number,
        (UNPACK / "war3map-recovered.j").read_bytes(),
        (UNPACK / "war3map.w3u").read_bytes(),
    )
