"""Design doc 9-2 steps 1-3: where does the value head's forecast go wrong, and does any
map-visible simulator scalar carry information it is missing?

Input: the JSON lines `or-ordr-cli value-probe` writes (one row per policy decision: V, the
episode's final return R, and simulator scalars from the observation the policy saw).

Method (all numbers are per-seed grouped, so one long episode does not outvote a short one):
  1. Large-error states: mid-game rows (rounds 20-50), |R - V| top quintile vs bottom quintile
     inside 5-round buckets; standardized mean difference (SMD) of every scalar.
  2. Small separate predictor: ridge regression of R on [V] (calibration only) versus [V + one
     candidate as 8 quantile bins x round bucket], fitted on half the seeds and scored on the
     other half (both ways). The gain in explained variance on held-out seeds is the evidence;
     a per-seed bootstrap gives its 95% interval.
Nothing here trains the policy.
"""
import json, sys, math
import numpy as np

path = sys.argv[1]
out_json = sys.argv[2] if len(sys.argv) > 2 else None
rows = [json.loads(l) for l in open(path, encoding="utf-8") if l.strip()]
names = list(rows[0]["x"].keys())
seed = np.array([r["seed"] for r in rows])
rnd = np.array([r["round"] for r in rows], dtype=float)
V = np.array([r["v"] for r in rows], dtype=float)
R = np.array([r["r"] for r in rows], dtype=float)
X = np.array([[r["x"][n] for n in names] for r in rows], dtype=float)

# Derived, map-visible: rounds until the next boss round. The schedule is read off the probe
# itself (rounds whose observation carries `boss`), which is the map's fixed schedule.
boss_rounds = sorted(set(int(r["round"]) for r in rows if r["x"]["boss"] > 0.5))
def to_next_boss(x):
    for b in boss_rounds:
        if b >= x:
            return b - x
    return 99.0
nb = np.array([to_next_boss(int(x)) for x in rnd], dtype=float)
names.append("rounds_to_next_boss"); X = np.column_stack([X, nb])
lp = np.log1p(np.maximum(X[:, names.index("army_power")], 0.0))
names.append("log_power_x_boss_soon"); X = np.column_stack([X, lp * (nb <= 3)])

# Episode weights: every episode counts once (1 / its decisions), as the trainer weights them.
_, inv, counts = np.unique(seed, return_inverse=True, return_counts=True)
w_all = 1.0 / counts[inv]
useeds = np.unique(seed)

def ev(y, yhat, w):
    m = np.average(y, weights=w)
    vr = np.average((y - m) ** 2, weights=w)
    e = y - yhat
    me = np.average(e, weights=w)
    return 1.0 - np.average((e - me) ** 2, weights=w) / vr if vr > 1e-12 else float("nan")

def bins(col, edges):
    return np.digitize(col, edges)

def design(mask, cand):
    rb = np.minimum(rnd[mask] // 11, 5).astype(int)  # 6 round buckets
    cols = [np.ones(mask.sum()), V[mask]]
    if cand is not None:
        col = X[mask, cand]
        edges = np.unique(np.quantile(X[:, cand], np.linspace(0, 1, 9)[1:-1]))
        b = bins(col, edges)
        for k in range(len(edges) + 1):
            for j in range(6):
                cols.append(((b == k) & (rb == j)).astype(float))
    return np.column_stack(cols)

def fit_predict(train, test, cand, lam=1.0):
    A = design(train, cand); y = R[train]; w = w_all[train]
    Aw = A * w[:, None]
    reg = lam * np.eye(A.shape[1]); reg[0, 0] = 0.0; reg[1, 1] = 0.0
    beta = np.linalg.solve(A.T @ Aw + reg * w.sum() / len(w), Aw.T @ y)
    return design(test, cand) @ beta

def cv_pred(cand, base_mask):
    pred = np.full(len(R), np.nan)
    halves = [np.isin(seed, useeds[0::2]), np.isin(seed, useeds[1::2])]
    for k in range(2):
        tr = halves[1 - k] & base_mask; te = halves[k] & base_mask
        pred[te] = fit_predict(tr, te, cand)
    return pred

mid = (rnd >= 20) & (rnd <= 50)
report = {"rows": int(len(R)), "seeds": int(len(useeds)), "boss_rounds": boss_rounds,
          "raw_ev_all": ev(R, V, w_all), "raw_ev_mid": ev(R[mid], V[mid], w_all[mid])}
base_all = cv_pred(None, np.ones(len(R), bool)); base_mid = cv_pred(None, mid)
report["cal_ev_all"] = ev(R, base_all, w_all)
report["cal_ev_mid"] = ev(R[mid], base_mid[mid], w_all[mid])

# Step 1-2: large-error vs well-predicted states, mid-game, within 5-round buckets.
err = np.abs(R - V)
big = np.zeros(len(R), bool); small = np.zeros(len(R), bool)
for b0 in range(20, 51, 5):
    m = mid & (rnd >= b0) & (rnd < b0 + 5)
    if m.sum() < 50: continue
    hi, lo = np.quantile(err[m], [0.8, 0.2])
    big |= m & (err >= hi); small |= m & (err <= lo)
smd = {}
for j, n in enumerate(names):
    a, b = X[big, j], X[small, j]
    s = math.sqrt((a.var() + b.var()) / 2.0)
    smd[n] = float((a.mean() - b.mean()) / s) if s > 0 else 0.0
report["smd_big_vs_small_error"] = dict(sorted(smd.items(), key=lambda kv: -abs(kv[1])))
report["big_error_rows"] = int(big.sum()); report["small_error_rows"] = int(small.sum())

# Step 3: per-candidate held-out EV gain over the calibrated V, with a per-seed bootstrap.
rng = np.random.default_rng(20261123)
boot_idx = [rng.choice(len(useeds), len(useeds)) for _ in range(300)]
seed_pos = {s: i for i, s in enumerate(useeds)}
row_seed = np.array([seed_pos[s] for s in seed])
def boot_gain(pred, base, mask):
    gains = []
    for idx in boot_idx:
        cnt = np.bincount(idx, minlength=len(useeds))
        w = w_all * cnt[row_seed]
        m = mask & (w > 0)
        gains.append(ev(R[m], pred[m], w[m]) - ev(R[m], base[m], w[m]))
    return float(np.percentile(gains, 2.5)), float(np.percentile(gains, 97.5))
gains = {}
for j, n in enumerate(names):
    if np.unique(X[:, j]).size < 2:
        continue
    p_mid = cv_pred(j, mid)
    g = ev(R[mid], p_mid[mid], w_all[mid]) - report["cal_ev_mid"]
    lo, hi = boot_gain(p_mid, base_mid, mid)
    gains[n] = {"gain_mid": float(g), "ci95": [lo, hi]}
report["ev_gain_mid_by_candidate"] = dict(sorted(gains.items(), key=lambda kv: -kv[1]["gain_mid"]))
txt = json.dumps(report, indent=1, ensure_ascii=False)
print(txt)
if out_json:
    open(out_json, "w", encoding="utf-8").write(txt)