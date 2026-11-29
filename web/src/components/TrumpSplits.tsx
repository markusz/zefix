// How the trumps fall among the other three players, as one bar per split. A split opens
// into its seat orders: 4-3-3 into 4-3-3, 3-4-3 and 3-3-4 for left, across and right.

import { useState } from "react";
import type { Report } from "../core";
import { format } from "./Controls";
import { Hint } from "./Hint";
import { ChevronIcon } from "./Icons";

/** Rarer splits are summed into one row, so the chart stays short. */
const MAX_ROWS = 8;

const label = (counts: number[]) => counts.join("-");

export function TrumpSplits({ report, stale }: { report: Report; stale: boolean }) {
  const [open, setOpen] = useState<Set<string>>(new Set());
  // Splits come most frequent first.
  const shown = report.trump_splits.slice(0, MAX_ROWS);
  const others = report.trump_splits.slice(MAX_ROWS);
  if (shown.length === 0) return null;
  const rest = others.reduce((sum, s) => sum + s.p, 0);
  // The summed rest would dwarf the real splits, so it gets no bar and sets no scale.
  const max = Math.max(...shown.map((s) => s.p), Number.EPSILON);
  const width = (p: number) => `${(p / max) * 100}%`;
  const toggle = (key: string) => {
    const next = new Set(open);
    if (!next.delete(key)) next.add(key);
    setOpen(next);
  };
  return (
    <section className="card splits accent-results" aria-label="Trumpfverteilung">
      <header className="splits-head">
        Trumpfverteilung bei den anderen{" "}
        <Hint>
          Wie viele Trumpf die drei anderen Spieler halten, egal wer wie viele hat: 4-3-3 umfasst
          auch 3-4-3 und 3-3-4. Ein Klick auf eine Zeile zeigt, wer wie viele hat.
        </Hint>
      </header>
      <div className={`split-rows ${stale ? "stale" : ""}`}>
        {shown.map((split) => {
          const key = label(split.counts);
          const expandable = split.orders.length > 1;
          const isOpen = expandable && open.has(key);
          return (
            <div key={key} className="split-group" role="group">
              <button
                className={`split-row ${isOpen ? "open" : ""}`}
                disabled={!expandable}
                aria-expanded={expandable ? isOpen : undefined}
                onClick={() => toggle(key)}
                title={expandable ? `${key}: wer wie viele hat` : `${key}: ${format.percent(split.p)}`}
              >
                <span className="split-label">
                  <ChevronIcon size={14} className={`split-chevron ${expandable ? "" : "hidden"}`} />
                  {key}
                </span>
                <span className="split-track">
                  <span className="split-bar" style={{ width: width(split.p) }} />
                </span>
                <span className="split-value">{format.percent(split.p)}</span>
              </button>
              {isOpen && (
                <>
                  <span className="split-caption">Links – Gegenüber – Rechts</span>
                  {split.orders.map((order) => {
                    const [left, across, right] = order.counts;
                    return (
                      <div
                        key={label(order.counts)}
                        className="split-row order"
                        title={`Links ${left}, Gegenüber ${across}, Rechts ${right}: ${format.percent(order.p)}`}
                      >
                        <span className="split-label">{label(order.counts)}</span>
                        <span className="split-track">
                          <span className="split-bar" style={{ width: width(order.p) }} />
                        </span>
                        <span className="split-value">{format.percent(order.p)}</span>
                      </div>
                    );
                  })}
                </>
              )}
            </div>
          );
        })}
        {others.length > 0 && (
          <div className="split-row rest" title={`${others.length} seltenere Verteilungen zusammen`}>
            <span className="split-label">
              <ChevronIcon size={14} className="split-chevron hidden" />
              andere
            </span>
            <span className="split-track" />
            <span className="split-value">{format.percent(rest)}</span>
          </div>
        )}
      </div>
    </section>
  );
}
