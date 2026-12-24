"""Fit one regime's clock: a censored accelerated-failure-time model with a small network.

A row is one seat on one road at one sampled turn. If the seat went on to win by that road the
turns it really took are observed. Otherwise the game ended first and all that is known is that
the road would have taken longer than the game still ran: a right-censored row. The model is

    log(turns left + 3) = f(readings) + sigma * e,   e ~ standard logistic

and f is a straight line plus a few tanh units (see `Model` in learned_clock.rs, which evaluates
it the same way). Winners pull f onto the real time. Everybody else only objects to a clock that
had already run out when the game ended, and carries the weight `censored_weight`, because a
seat that never won says little about how long winning takes from where it stood.
"""
import numpy as np

np.seterr(divide="ignore", over="ignore", invalid="ignore")


def _log1pexp(z):
    return np.where(z > 30, z, np.log1p(np.exp(np.minimum(z, 30))))


def log_likelihood(mu, s, y, obs, wt):
    z = (y - mu) / np.exp(s)
    l1 = _log1pexp(z)
    return float((wt * np.where(obs, -s + z - 2 * l1, -l1)).sum())


def frame(x, whole=()):
    """The range each reading is held to and the scale it is read on. A reading that never
    varies is left out. The readings at the positions of `whole` are held to all of the range
    they were seen in: a setting few games were played with is still one of the settings."""
    low = np.percentile(x, 0.5, axis=0)
    high = np.percentile(x, 99.5, axis=0)
    for column in whole:
        low[column], high[column] = x[:, column].min(), x[:, column].max()
    clipped = np.clip(x, low, high)
    mean = clipped.mean(axis=0)
    scale = clipped.std(axis=0)
    index = np.flatnonzero(scale > 1e-9)
    return {"index": index, "low": low[index], "high": high[index], "mean": mean[index],
            "scale": scale[index]}


def inputs(fr, x):
    x = np.where(np.isfinite(x), x, 0.0)[:, fr["index"]]
    return (np.clip(x, fr["low"], fr["high"]) - fr["mean"]) / fr["scale"]


def fit_linear(z, y, obs, wt, ridge=1.0, iters=80):
    """Newton's method on (weights, bias, log sigma). Returns weights, bias, sigma."""
    n, p = z.shape
    X = np.column_stack([z, np.ones(n)])
    reg = ridge * np.ones(p + 1)
    reg[-1] = 0.0
    o = obs.astype(bool)
    A = X[o] * wt[o][:, None]
    beta = np.linalg.solve(A.T @ X[o] + np.diag(reg) + 1e-9 * np.eye(p + 1), A.T @ y[o])
    s = float(np.log(max(np.std(y[o] - X[o] @ beta), 0.03)))

    def objective(b, s_):
        return log_likelihood(X @ b, s_, y, obs, wt) - 0.5 * float((reg * b * b).sum())

    last = objective(beta, s)
    for _ in range(iters):
        sigma = np.exp(s)
        r = (y - X @ beta) / sigma
        pz = 1.0 / (1.0 + np.exp(-np.clip(r, -30, 30)))
        w = np.where(obs, 1 - 2 * pz, -pz) * wt
        h = np.where(obs, -2 * pz * (1 - pz), -pz * (1 - pz)) * wt
        g = np.concatenate([-(X.T @ w) / sigma - reg * beta, [float((np.where(obs, -1.0, 0.0) * wt - w * r).sum())]])
        H = np.zeros((p + 2, p + 2))
        H[:p + 1, :p + 1] = (X.T * h) @ X / sigma ** 2 - np.diag(reg)
        H[:p + 1, p + 1] = H[p + 1, :p + 1] = X.T @ (h * r + w) / sigma
        H[p + 1, p + 1] = float((h * r * r + w * r).sum())
        try:
            step = np.linalg.solve(H - 1e-6 * np.eye(p + 2), g)
        except np.linalg.LinAlgError:
            step = -g
        if float(step @ g) > 0:
            step = -g / (np.abs(np.diag(H)) + 1e-6)
        t, improved = 1.0, False
        while t > 1e-6:
            nb = beta - t * step[:p + 1]
            ns = float(np.clip(s - t * step[p + 1], np.log(0.02), np.log(5.0)))
            cur = objective(nb, ns)
            if cur > last:
                improved = True
                break
            t *= 0.5
        if not improved:
            break
        gain = cur - last
        beta, s, last = nb, ns, cur
        if gain < 1e-8 * max(1.0, abs(last)):
            break
    return beta[:p], float(beta[p]), float(np.exp(s))


# Fewest Adam steps a network is trained for, however few rows its regime has.
FEWEST_STEPS = 1500


def fit_network(z, y, obs, wt, linear, bias, sigma, hidden=8, epochs=120, rate=0.005,
                decay=1e-2, batch=4096, seed=1):
    """Adam from the straight-line fit. Returns linear, hidden rows (weights then bias), out,
    bias, sigma."""
    rng = np.random.default_rng(seed)
    n, p = z.shape
    P = {
        "W1": rng.normal(0, 1 / np.sqrt(p), (p, hidden)), "b1": np.zeros(hidden),
        "W2": rng.normal(0, 0.01 / np.sqrt(hidden), hidden), "lin": linear.copy(),
        "b2": np.array(bias), "s": np.array(np.log(sigma)),
    }
    m = {k: np.zeros_like(v) for k, v in P.items()}
    v = {k: np.zeros_like(v) for k, v in P.items()}
    step = 0
    # A small regime still gets enough steps to bend: smaller batches, and more passes.
    batch = min(batch, max(256, n // 8))
    epochs = max(epochs, -(-FEWEST_STEPS * batch // n))
    for epoch in range(epochs):
        order = rng.permutation(n)
        for start in range(0, n, batch):
            idx = order[start:start + batch]
            zb, yb, ob, wb = z[idx], y[idx], obs[idx], wt[idx]
            H = np.tanh(zb @ P["W1"] + P["b1"])
            mu = H @ P["W2"] + P["b2"] + zb @ P["lin"]
            sg = np.exp(P["s"])
            r = (yb - mu) / sg
            pz = 1.0 / (1.0 + np.exp(-np.clip(r, -30, 30)))
            dl = np.where(ob, 1 - 2 * pz, -pz) * wb
            norm = wb.sum()
            dmu = dl / sg / norm
            dH = np.outer(dmu, P["W2"]) * (1 - H * H)
            G = {
                "W2": H.T @ dmu + decay * P["W2"], "b2": dmu.sum(),
                "lin": zb.T @ dmu + decay * P["lin"],
                "W1": zb.T @ dH + decay * P["W1"], "b1": dH.sum(0),
                "s": -float((np.where(ob, -1.0, 0.0) * wb - dl * r).sum()) / norm,
            }
            step += 1
            lr = rate * min(1.0, step / 50) * 0.5 * (1 + np.cos(np.pi * epoch / epochs))
            for k in P:
                m[k] = 0.9 * m[k] + 0.1 * G[k]
                v[k] = 0.999 * v[k] + 0.001 * G[k] * G[k]
                P[k] = P[k] - lr * (m[k] / (1 - 0.9 ** step)) / (np.sqrt(v[k] / (1 - 0.999 ** step)) + 1e-8)
            P["s"] = np.clip(P["s"], np.log(0.02), np.log(3.0))
    rows = [list(P["W1"][:, j]) + [float(P["b1"][j])] for j in range(hidden)]
    return P["lin"], np.array(rows), P["W2"], float(P["b2"]), float(np.exp(P["s"]))


def fit_regime(x, y, obs, censored_weight, hidden=8, ridge=1.0, seed=1, epochs=120, row_weight=None,
               seeds=None, whole=()):
    """One regime's model as plain lists, the shape `clock_model.json` holds. `row_weight`
    scales single rows, for games that should count for less than the others.

    A network's start is drawn at random, and some draws never leave the straight line they
    start from. With `seeds` the network is fitted from each of them and the one the fitted
    rows are likeliest under is kept."""
    fr = frame(x, whole)
    z = inputs(fr, x)
    wt = np.where(obs, 1.0, censored_weight)
    if row_weight is not None:
        wt = wt * row_weight
    if censored_weight <= 0:
        keep = obs.astype(bool)
        z, y, obs, wt = z[keep], y[keep], obs[keep], wt[keep]
    linear, bias, sigma = fit_linear(z, y, obs, wt, ridge=ridge)
    rows, out = np.zeros((0, z.shape[1] + 1)), np.zeros(0)
    likelihood = {}
    if hidden > 0:
        best = None
        for start in seeds or (seed,):
            net = fit_network(z, y, obs, wt, linear, bias, sigma, hidden=hidden, seed=start,
                              epochs=epochs)
            mu = z @ net[0] + np.tanh(z @ net[1][:, :-1].T + net[1][:, -1]) @ net[2] + net[3]
            likelihood[start] = log_likelihood(mu, np.log(net[4]), y, obs, wt) / float(wt.sum())
            if best is None or likelihood[start] > likelihood[best[0]]:
                best = (start, net)
        seed, (linear, rows, out, bias, sigma) = best
    return {
        "seed": int(seed), "likelihood": {str(k): float(v) for k, v in likelihood.items()},
        "index": [int(i) for i in fr["index"]],
        "low": [float(v) for v in fr["low"]], "high": [float(v) for v in fr["high"]],
        "mean": [float(v) for v in fr["mean"]], "scale": [float(v) for v in fr["scale"]],
        "linear": [float(v) for v in linear],
        "hidden": [[float(v) for v in row] for row in rows],
        "out": [float(v) for v in out],
        "bias": float(bias), "sigma": float(sigma),
        "censored_weight": float(censored_weight),
        "rows": int(len(y)), "winners": int(obs.sum()),
    }


def log_turns(model, x):
    """The model's answer for rows of raw readings; the arithmetic of `Model::log_turns`."""
    index = np.array(model["index"], dtype=int)
    x = np.where(np.isfinite(x), x, 0.0)[:, index]
    z = (np.clip(x, model["low"], model["high"]) - np.array(model["mean"])) / np.array(model["scale"])
    answer = model["bias"] + z @ np.array(model["linear"])
    if model["hidden"]:
        rows = np.array(model["hidden"])
        answer = answer + np.tanh(z @ rows[:, :-1].T + rows[:, -1]) @ np.array(model["out"])
    return answer


def turns(model, x, offset=3.0):
    """Turns left at the fitted speed; the arithmetic of `Model::turns`."""
    return np.maximum(np.exp(np.clip(log_turns(model, x), -8.0, 12.0)) - offset, 0.0)
