"""Figures and a summary table from bench_steal.csv (DuckDB reads it, matplotlib draws).

One figure per PDF, fonts of at least 12 pt, legends outside the data.
    python experiments/steal/plot_steal.py
"""
from pathlib import Path

import duckdb
import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt

HERE = Path(__file__).parent
FIGURES = HERE / "figures"
MODES = ["counter", "steal", "steal+cost"]
COLORS = {"counter": "#444444", "steal": "#1f77b4", "steal+cost": "#d62728"}
SKEWS = ["uniform", "head", "power"]
plt.rcParams.update({"font.size": 13, "axes.labelsize": 13, "legend.fontsize": 12, "xtick.labelsize": 12, "ytick.labelsize": 12})


def load():
    con = duckdb.connect()
    con.sql(f"CREATE VIEW bench AS SELECT * FROM read_csv_auto('{HERE / 'bench_steal.csv'}')")
    return con


def summary(con):
    """Median time of each mode and its ratio to the shared counter (below 1: faster)."""
    con.sql("""
        CREATE VIEW wide AS
        SELECT kind, skew, jobs, wide_threads, participants, load,
               max(median_us) FILTER (mode = 'counter') AS counter_us,
               max(median_us) FILTER (mode = 'steal') AS steal_us,
               max(median_us) FILTER (mode = 'steal+cost') AS cost_us,
               max(imbalance) FILTER (mode = 'counter') AS counter_imbalance,
               max(imbalance) FILTER (mode = 'steal+cost') AS cost_imbalance,
               max(sequential_us) AS sequential_us
        FROM bench GROUP BY ALL""")
    con.sql("""COPY (SELECT *, steal_us / counter_us AS steal_ratio, cost_us / counter_us AS cost_ratio
               FROM wide ORDER BY kind, load, skew, jobs, wide_threads)
               TO '""" + str(HERE / "summary.csv") + "' (HEADER)")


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
    fig.legend(loc="upper center", ncol=3, frameon=False)
    fig.tight_layout(rect=(0, 0, 1, 0.92))
    fig.savefig(FIGURES / f"speedup_{kind}_{skew}_load{load_n}.pdf")
    plt.close(fig)


def ratio_figure(con, kind, load_n, threads=8):
    rows = con.sql(f"""SELECT skew, jobs, steal_us / counter_us, cost_us / counter_us FROM wide
        WHERE kind='{kind}' AND load={load_n} AND wide_threads={threads} ORDER BY skew, jobs""").fetchall()
    order = {s: i for i, s in enumerate(SKEWS)}
    rows.sort(key=lambda r: (order[r[0]], r[1]))
    fig, ax = plt.subplots(figsize=(8.4, 4.6))
    xs = range(len(rows))
    ax.bar([x - 0.2 for x in xs], [r[2] for r in rows], 0.4, color=COLORS["steal"], label="steal")
    ax.bar([x + 0.2 for x in xs], [r[3] for r in rows], 0.4, color=COLORS["steal+cost"], label="steal+cost")
    ax.axhline(1.0, color=COLORS["counter"], lw=1.5, label="shared counter (= 1)")
    ax.set_xticks(list(xs), [f"{r[0]}\n{r[1]}" for r in rows], fontsize=12)
    ax.set(ylabel="time relative to the counter (below 1: faster)")
    fig.legend(loc="upper center", ncol=3, frameon=False)
    fig.tight_layout(rect=(0, 0, 1, 0.92))
    fig.savefig(FIGURES / f"ratio_{kind}_load{load_n}.pdf")
    plt.close(fig)


def main():
    FIGURES.mkdir(exist_ok=True)
    con = load()
    summary(con)
    for kind in ["busy", "copy"]:
        for load_n in [0, 8]:
            ratio_figure(con, kind, load_n)
            for skew in SKEWS:
                speedup_figure(con, kind, skew, load_n)


main()
