// App state and layout. One layout for every width: CSS stacks the two columns into tabs on
// phones and hides query-language text there (`.code-only`).

import { useEffect, useMemo, useState } from "react";
import { core } from "./core";
import { isDesktop, useSimulation } from "./engine";
import type { Run } from "./engine";
import type { Model } from "./model";
import { Brand, GamePicker, PositionPicker, PrecisionPicker, ShareButton } from "./components/Header";
import { CodeToggle } from "./components/Controls";
import { HelpDialog } from "./components/Help";
import { Hint } from "./components/Hint";
import { HandIcon, LensIcon } from "./components/Icons";
import { Queries } from "./components/Queries";
import { TrumpSplits } from "./components/TrumpSplits";
import { Seats } from "./components/Seats";
import { ShareDialog } from "./components/Share";
import { EditContext } from "./components/TileRow";
import type { EditState } from "./components/TileRow";

/** About ±0,1 percentage points natively; the browser simulates on one core, so ±0,3 there. */
const DEFAULT_ITERATIONS = isDesktop() ? 1_000_000 : 100_000;

type Tab = "seats" | "queries";

/** A shared link wins over the default; a broken one opens the share dialog with the reason. */
/** The last model in this browser, with the query names that links leave out. */
const SAVED_KEY = "zefix:model";

function saved(): Model | null {
  try {
    const text = localStorage.getItem(SAVED_KEY);
    return text ? (JSON.parse(text) as Model) : null;
  } catch {
    return null;
  }
}

function initialModel(): { model: Model; linkError?: string } {
  const linked = core.fromLink(location.hash);
  if (linked === null) return { model: core.defaultModel() };
  if ("err" in linked) return { model: core.defaultModel(), linkError: linked.err };
  // A reload, not a link from elsewhere: keep the names this browser gave the queries.
  const own = saved();
  const same = own !== null && JSON.stringify(core.linkFragment(own)) === JSON.stringify(core.linkFragment(linked.ok));
  return { model: same ? own : linked.ok };
}

export function App() {
  const [initial] = useState(initialModel);
  const [model, setModel] = useState(initial.model);
  const [iterations, setIterations] = useState(DEFAULT_ITERATIONS);
  const [edit, setEdit] = useState<EditState>({ selected: null, picker: null });
  const [tab, setTab] = useState<Tab>("seats");
  const [sharing, setSharing] = useState(initial.linkError !== undefined);
  const [helping, setHelping] = useState(false);
  const [seatsText, setSeatsText] = useState(false);

  const info = useMemo(() => core.gameInfo(model.game), [model.game]);
  const compiled = useMemo(() => {
    const result = core.compile(model);
    return "ok" in result ? result.ok : undefined;
  }, [model]);
  const layouts = useMemo(() => {
    const result = core.layout(model);
    return "ok" in result ? result.ok : undefined;
  }, [model]);
  const run = useSimulation(model, iterations);
  const problem = compiled?.problem ?? null;

  // The address bar mirrors the model: reloading keeps it, copying the address shares it.
  useEffect(() => {
    const fragment = core.linkFragment(model);
    // Replaced, not pushed: every edit would otherwise become a Back step.
    if ("ok" in fragment) history.replaceState(null, "", `#${fragment.ok}`);
    try {
      localStorage.setItem(SAVED_KEY, JSON.stringify(model));
    } catch {
      // Private windows may refuse storage; reloads then just lose the query names.
    }
  }, [model]);

  if ("err" in info) return <p className="fatal">{info.err}</p>;

  return (
    <EditContext value={{ edit, setEdit }}>
      <div className="app" data-tab={tab}>
        <header className="topbar">
          <div className="brand-strip">
            <Brand onHelp={() => setHelping(true)} />
          </div>
          <div className="controls">
            <span className="setting">
              <GamePicker game={model.game} onChange={(game) => setModel({ ...model, game })} />
            </span>
            <span className="setting">
              <PositionPicker model={model} onChange={(my_position) => setModel({ ...model, my_position })} />
            </span>
            <span className="setting desktop-only">
              <PrecisionPicker iterations={iterations} onChange={setIterations} />
            </span>
            <span className="desktop-only push-right">
              <ShareButton onClick={() => setSharing(true)} />
            </span>
          </div>
        </header>
        <nav className="tabs phone-only" aria-label="Bereiche">
          <button className={tab === "seats" ? "on" : ""} onClick={() => setTab("seats")}>
            <HandIcon className="tab-icon seats-icon" /> Blätter
          </button>
          <button className={tab === "queries" ? "on" : ""} onClick={() => setTab("queries")}>
            <LensIcon className="tab-icon queries-icon" /> Analyse
          </button>
        </nav>
        <main className="columns">
          <div className="column column-seats">
            <div className="section-head desktop-only">
              <h2 className="section-title">Blätter</h2>
              <Hint>
                Was du über die Hände weißt oder annimmst. Eine Karte liegt fest; eine Regel sagt, wie
                viele einer Sorte es sind. Hände ohne Angaben werden zufällig gemischt.
              </Hint>
              <span className="push">
                <CodeToggle on={seatsText} onChange={setSeatsText} />
              </span>
            </div>
            <Seats
              model={model}
              setModel={setModel}
              info={info.ok}
              compiled={compiled}
              problem={problem}
              showText={seatsText}
              layouts={layouts}
            />
          </div>
          <div className="column column-queries">
            <div className="section-head">
              <h2 className="section-title desktop-only">Analyse</h2>
              <span className="desktop-only">
                <Hint>
                  Fragen an jedes gemischte Blatt, z. B. „Hat ein Gegner mindestens vier Trumpf?“. Die
                  Zahl ist der Anteil der Blätter, auf die die Frage zutrifft.
                </Hint>
              </span>
              <Status run={run} />
            </div>
            {run.report && <TrumpSplits report={run.report} stale={run.stale} />}
            <Queries model={model} setModel={setModel} info={info.ok} compiled={compiled} problem={problem} run={run} />
            <div className="phone-only phone-settings">
              <PrecisionPicker iterations={iterations} onChange={setIterations} />
            </div>
          </div>
        </main>
        <HelpDialog open={helping} onClose={() => setHelping(false)} />
        <ShareDialog
          open={sharing}
          model={model}
          onClose={() => setSharing(false)}
          onImport={(m) => {
            setModel(m);
            setEdit({ selected: null, picker: null });
          }}
          initialMessage={initial.linkError}
        />
      </div>
    </EditContext>
  );
}

function Status({ run }: { run: Run }) {
  const { status } = run;
  switch (status.kind) {
    case "running":
      return (
        <div className="status">
          <div className="progress" role="progressbar" aria-valuenow={Math.round(status.fraction * 100)}>
            <div style={{ width: `${status.fraction * 100}%` }} />
          </div>
          <button className="link-button desktop-only" onClick={run.stop}>
            Stopp
          </button>
        </div>
      );
    case "finished":
      return null;
    case "stopped":
      return (
        <p className="status muted small-text">
          Angehalten.{" "}
          <button className="link-button" onClick={run.restart}>
            Neu starten
          </button>
        </p>
      );
    case "failed":
      return <p className="status error-text">{status.message}</p>;
    case "invalid": {
      const p = status.problem;
      const text =
        p.kind === "noQueries"
          ? "Füge eine Frage mit mindestens einem Baustein hinzu."
          : p.kind === "filter"
            ? "Die weitere Bedingung enthält einen Fehler."
            : p.kind === "query"
              ? "Eine Frage enthält einen Fehler."
              : p.message;
      return <p className="status error-text">{text}</p>;
    }
  }
}
