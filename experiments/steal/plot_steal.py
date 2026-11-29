"""Figures and a summary table from bench_steal.csv (DuckDB reads it, matplotlib draws).

One figure per PDF, fonts of at least 12 pt, legends outside the data.
    python experiments/steal/plot_steal.py [folder with bench_steal.csv]
"""
import sys
from pathlib import Path

import duckdb
import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt

HERE = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).parent
FIGURES = HERE / "figures"
COLORS = {"counter": "#444444", "steal": "#1f77b4", "steal+cost": "#d62728", "lpt": "#2ca02c", "lpt+steal": "#9467bd", "auto": "#ff7f0e"}
MODES = []  # read from the data in main()
SKEWS = ["uniform", "head", "power"]
plt.rcParams.update({"font.size": 13, "axes.labelsize": 13, "legend.fontsize": 12, "xtick.labelsize": 12, "ytick.labelsize": 12})


def load():
    con = duckdb.connect()
    con.sql(f"CREATE VIEW bench AS SELECT * FROM read_csv_auto('{HERE / 'bench_steal.csv'}')")
    return con


def summary(con):
    """Each mode's median time over the shared counter's in the same configuration
    (ratio below 1: faster), with both imbalances. One row per configuration and mode."""
    con.sql("""
        CREATE VIEW wide AS
        SELECT b.kind, b.skew, b.jobs, b.wide_threads, b.participants, b.load, b.mode,
               b.median_us, c.median_us AS counter_us, b.median_us / c.median_us AS ratio,
               b.imbalance, c.imbalance AS counter_imbalance, b.sequential_us
        FROM bench b JOIN bench c USING (kind, skew, jobs, wide_threads, load)
        WHERE c.mode = 'counter' AND b.mode <> 'counter'""")
    con.sql("COPY (SELECT * FROM wide ORDER BY kind, load, skew, jobs, wide_threads, mode) TO '"
            + str(HERE / "summary.csv") + "' (HEADER)")


def speedup_figure(con, kind, skew, load_n, jobs=512):
    rows = con.sql(f"""SELECT participants, mode, any_value(sequential_us) / median(median_us) AS speedup
        FROM bench WHERE kind='{kind}' AND skew='{skew}' AND load={load_n} AND jobs={jobs}
        GROUP BY ALL ORDER BY participants""").fetchall()
    fig, ax = plt.subplots(figsize=(6.4, 4.6))
    for mode in MODES:
        pts = [(p, s) for p, m, s in rows if m == mode]
        ax.plot(*zip(*pts), marker="o", color=COLORS[mode], label=mode)
    ax.set(xlabel="threads taking part", ylabel="speedup over one thread", xscale="log", xticks=[2, 3, 5, 9, 17], xticklabels=[2, 3, 5, 9, 17])
    ax.grid(alpha=0.3)
    fig.legend(loc="upper center", ncol=min(len(MODES), 3), frameon=False)
    fig.tight_layout(rect=(0, 0, 1, 0.86 if len(MODES) > 3 else 0.92))
    fig.savefig(FIGURES / f"speedup_{kind}_{skew}_load{load_n}.pdf")
    plt.close(fig)


def ratio_figure(con, kind, load_n, threads=8):
    others = [m for m in MODES if m != "counter"]
    rows = con.sql(f"""SELECT skew, jobs, mode, ratio FROM wide
        WHERE kind='{kind}' AND load={load_n} AND wide_threads={threads}""").fetchall()
    order = {s: i for i, s in enumerate(SKEWS)}
    groups = sorted({(r[0], r[1]) for r in rows}, key=lambda g: (order[g[0]], g[1]))
    ratio = {(r[0], r[1], r[2]): r[3] for r in rows}
    fig, ax = plt.subplots(figsize=(9.6, 4.8))
    width = 0.8 / len(others)
    for k, mode in enumerate(others):
        xs = [g + (k - (len(others) - 1) / 2) * width for g in range(len(groups))]
        ax.bar(xs, [ratio[(s, j, mode)] for s, j in groups], width, color=COLORS[mode], label=mode)
    ax.axhline(1.0, color=COLORS["counter"], lw=1.5, label="shared counter (= 1)")
    ax.set_xticks(list(range(len(groups))), [f"{s}\n{j}" for s, j in groups], fontsize=12)
    ax.set(ylabel="time relative to the counter (below 1: faster)")
    fig.legend(loc="upper center", ncol=len(others) + 1, frameon=False)
    fig.tight_layout(rect=(0, 0, 1, 0.9))
    fig.savefig(FIGURES / f"ratio_{kind}_load{load_n}.pdf")
    plt.close(fig)


def main():
    FIGURES.mkdir(exist_ok=True)
    con = load()
    MODES.extend(m for (m,) in con.sql("SELECT DISTINCT mode FROM bench ORDER BY mode = 'counter' DESC, mode").fetchall())
    summary(con)
    for kind in ["busy", "copy"]:
        for load_n in [0, 8]:
            ratio_figure(con, kind, load_n)
            for skew in SKEWS:
                speedup_figure(con, kind, skew, load_n)


main()
