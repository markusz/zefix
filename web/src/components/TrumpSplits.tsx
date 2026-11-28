// How the trumps fall among the other three players, as one bar per split.

import type { Report } from "../core";
import { format } from "./Controls";
import { Hint } from "./Hint";

/** Rarer splits are summed into one row, so the chart stays short. */
const MAX_ROWS = 8;

export function TrumpSplits({ report, stale }: { report: Report; stale: boolean }) {
  // Splits come most frequent first.
  const shown = report.trump_splits.slice(0, MAX_ROWS);
  const others = report.trump_splits.slice(MAX_ROWS);
  const rest = others.reduce((sum, s) => sum + s.p, 0);
  const rows = [
    ...shown.map((s) => ({ label: s.counts.join("-"), p: s.p, rest: false })),
    ...(others.length > 0 ? [{ label: "andere", p: rest, rest: true }] : []),
  ];
  // The summed rest would dwarf the real splits, so it gets no bar and sets no scale.
  const max = Math.max(...shown.map((s) => s.p), Number.EPSILON);
  if (rows.length === 0) return null;
  return (
    <section className="card splits accent-results" aria-label="Trumpfverteilung">
      <header className="splits-head">
        Trumpfverteilung bei den anderen{" "}
        <Hint>
          Wie viele Trumpf die drei anderen Spieler halten, egal wer wie viele hat: 4-3-3 umfasst
          auch 3-4-3 und 3-3-4.
        </Hint>
      </header>
      <div className={`split-rows ${stale ? "stale" : ""}`}>
        {rows.map((r) => (
          <div
            key={r.label}
            className={`split-row ${r.rest ? "rest" : ""}`} title={r.rest ? `${others.length} seltenere Verteilungen zusammen` : `${r.label}: ${format.percent(r.p)}`}
          >
            <span className="split-label">{r.label}</span>
            <span className="split-track">
              {!r.rest && <span className="split-bar" style={{ width: `${(r.p / max) * 100}%` }} />}
            </span>
            <span className="split-value">{format.percent(r.p)}</span>
          </div>
        ))}
      </div>
    </section>
  );
}
