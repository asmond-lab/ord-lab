import sys, json, struct
sys.path.insert(0, r'C:/Users/123/OmO Projects/ord-lab')
from ordr.objects import UNPACK

def parse_leveled(data):
    pos = 4
    tables = []
    for t in range(2):
        n = struct.unpack_from('<I', data, pos)[0]; pos += 4
        ents = {}
        try:
            for _ in range(n):
                orig = data[pos:pos+4].decode('latin1'); pos += 4
                new = data[pos:pos+4].decode('latin1'); pos += 4
                mods = struct.unpack_from('<I', data, pos)[0]; pos += 4
                fields = {}
                for _ in range(mods):
                    fid = data[pos:pos+4].decode('latin1'); pos += 4
                    ftype = struct.unpack_from('<I', data, pos)[0]; pos += 4
                    level = struct.unpack_from('<i', data, pos)[0]; pos += 4
                    dp = struct.unpack_from('<i', data, pos)[0]; pos += 4
                    if ftype == 0:
                        v = struct.unpack_from('<i', data, pos)[0]; pos += 4
                    elif ftype in (1,2):
                        v = struct.unpack_from('<f', data, pos)[0]; pos += 4
                    else:
                        e = data.index(b'\x00', pos); v = data[pos:e].decode('latin1'); pos = e+1
                    fields.setdefault(fid, {})[level] = v
                ents[new if t==1 else orig] = fields
        except Exception as exc:
            print('partial table', t, exc)
        tables.append(ents)
    return tables
t = parse_leveled((UNPACK/'war3map.w3a').read_bytes())
for ti, tab in enumerate(t):
    if 'A0KQ' in tab:
        print('A0KQ table', ti, json.dumps(tab['A0KQ'], ensure_ascii=False, default=str))
