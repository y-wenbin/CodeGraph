import { useMemo } from "react";
import { api } from "../api";
import { Problem, Rows, SymbolRow, Waiting } from "../components/bits";
import { shortName, untested, untestedByModule } from "../model";
import { plural, useApp, useLoad } from "../shell";

const stripFile = (id: string) => id.replace(/^file::/, "");

export function HealthView() {
  const { revision, model, spotlight } = useApp();
  const load = useLoad(`health@${revision}`, () => api.health());
  const bare = useMemo(() => untested(model), [model]);
  const byModule = useMemo(() => untestedByModule(model), [model]);
  if (load.state === "error") return <Problem error={load.error} onRetry={load.retry} />;
  if (load.state === "loading") return <Waiting what="health" />;
  const { circular_dependencies: cycles, churn_hotspots: hot } = load.data;
  const most = Math.max(1, ...hot.map((h) => h.git_churn));
  const flat = hot.length > 1 && hot.every((h) => h.git_churn === hot[0].git_churn);
  const longest = Math.max(1, ...hot.map((h) => h.loc));
  const inFiles = (files: string[]) => model.nodes.filter((n) => files.includes(n.file)).map((n) => n.id);

  return (
    <div className="page">
      <header>
        <h1>{cycles.length === 0 ? "No import cycles" : plural(cycles.length, "import cycle")}, {plural(bare.length, "symbol")} without a direct test</h1>
      </header>
      <div className="cards">
        <section className="card">
          <h3>Import cycles</h3>
          {cycles.length === 0 ? <p>No files import each other in a loop.</p> : <p>These files can’t be understood, tested or moved separately.</p>}
          {cycles.map((c) => {
            const files = c.map(stripFile);
            return (
              <div key={c.join()} className="cycle">
                <Loop size={c.length} />
                <ul>{files.map((f) => <li key={f} title={f}>{f}</li>)}</ul>
                <button type="button" className="btn small" onClick={() => spotlight(inFiles(files), `Import cycle across ${plural(files.length, "file")}`)}>Show on the map</button>
              </div>
            );
          })}
        </section>
        <section className="card">
          <h3>Code without a direct test, most depended-on first</h3>
          <p>No test calls these directly, though one can reach them through other code.</p>
          <Rows items={bare.filter((n) => n.fanIn > 0)} render={(n) => <SymbolRow key={n.id} node={n} note={plural(n.fanIn, "dependent")} />} />
          <button type="button" className="btn small" onClick={() => spotlight(bare.map((n) => n.id), `${plural(bare.length, "symbol")} without a direct test`)}>Show all on the map</button>
        </section>
        <section className="card">
          <h3>{flat ? "Largest files" : "Files that change most"}</h3>
          <p>{flat ? "Every file has the same number of commits, so these are ranked by size." : "Frequent change in a large file is where bugs tend to gather."}</p>
          <div className="bars">
            {hot.slice(0, 8).map((h) => (
              <div key={h.file_path} className="bar" title={`${h.file_path}: ${plural(h.git_churn, "commit")}, ${plural(h.loc, "line")}, ${plural(h.symbol_count, "symbol")}`}>
                <span className="bar-name">{h.file_path}</span>
                <span className="bar-track"><i style={{ transform: `scaleX(${flat ? h.loc / longest : h.git_churn / most})` }} /></span>
                <span className="bar-value">{flat ? plural(h.loc, "line") : plural(h.git_churn, "commit")}</span>
              </div>
            ))}
          </div>
        </section>
        <section className="card">
          <h3>Modules with the most code without a direct test</h3>
          <p>Functions, methods and types that no test calls directly.</p>
          <div className="bars">
            {byModule.slice(0, 8).map((m) => (
              <div key={m.id} className="bar" title={`${m.name}: ${m.bare} of ${m.total} without a direct test`}>
                <span className="bar-name">{shortName(m.name)}</span>
                <span className="bar-track"><i style={{ transform: `scaleX(${m.bare / m.total})` }} /></span>
                <span className="bar-value">{m.bare} of {m.total}</span>
              </div>
            ))}
          </div>
        </section>
      </div>
    </div>
  );
}

function Loop({ size }: { size: number }) {
  const n = Math.min(size, 8);
  return (
    <svg width="56" height="56" viewBox="-28 -28 56 56" aria-hidden="true" className="loop">
      <circle r="19" />
      {Array.from({ length: n }, (_, i) => {
        const a = (i / n) * Math.PI * 2 - Math.PI / 2;
        return <circle key={i} className="loop-dot" cx={Math.cos(a) * 19} cy={Math.sin(a) * 19} r="4.5" />;
      })}
    </svg>
  );
}
