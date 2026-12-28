import { api } from "../api";
import { Empty, Problem, Row, Rows, SymbolRow, Waiting } from "../components/bits";
import { Icon } from "../components/Icon";
import { plural, useApp, useLoad } from "../shell";

export function ProductView() {
  const { revision, model, go, select } = useApp();
  const load = useLoad(`product@${revision}`, async () => {
    const [cover, map, drift] = await Promise.all([api.featureCoverage(), api.product(), api.designDrift()]);
    return { cover, map, drift };
  });
  if (load.state === "error") return <Problem error={load.error} onRetry={load.retry} />;
  if (load.state === "loading") return <Waiting what="features" />;
  const { cover, map, drift } = load.data;
  const features = cover.features;
  const screens = model.nodes.filter((n) => n.kind === "ui_surface" || n.kind === "ui_element");
  const gaps = features.filter((f) => f.e2e_tests + f.unit_tests === 0 || f.prototypes === 0);

  if (features.length === 0) {
    return (
      <div className="page">
        <Empty icon="product" title="No features linked yet">
          <p>
            {screens.length > 0
              ? `The Cartographer found ${plural(screens.length, "screen and control", "screens and controls")} in your code. Open one and choose Connect to tie it to a feature, a design or a ticket.`
              : "Open any symbol and choose Connect to tie it to a feature, a design or a ticket. Links are saved in the project’s product.yaml, so your team gets them too."}
          </p>
        </Empty>
        {screens.length > 0 && <section className="card"><h3>Screens and controls</h3><Rows items={screens} render={(n) => <SymbolRow key={n.id} node={n} />} /></section>}
      </div>
    );
  }
  const cell = (n: number, one: string, missing: string) => (n > 0 ? <span>{plural(n, one)}</span> : <span className="gap"><Icon name="warn" size={14} /> {missing}</span>);
  return (
    <div className="page">
      <header>
        <h1>{gaps.length === 0 ? "Every feature has a design and a test" : `${plural(gaps.length, "feature")} of ${features.length} ${gaps.length === 1 ? "has" : "have"} a gap`}</h1>
      </header>
      <div className="table-wrap">
        <table>
          <thead><tr><th scope="col">Feature</th><th scope="col">Design</th><th scope="col">Interface</th><th scope="col">Code</th><th scope="col">Tests</th><th scope="col">Tickets</th></tr></thead>
          <tbody>
            {features.map((f) => (
              <tr key={f.feature_id}>
                <th scope="row">
                  <button type="button" className="text-btn" onClick={() => select(f.feature_id)}>{f.feature_name}</button>
                  {f.flags.length > 0 && <span className="row-sub">Behind {f.flags.join(", ")}</span>}
                </th>
                <td>{cell(f.prototypes, "design", "No design")}</td>
                <td>{f.ui_elements > 0 ? plural(f.ui_elements, "part") : <span className="quiet">None</span>}</td>
                <td>{plural(f.code_symbols, "symbol")}</td>
                <td>{cell(f.e2e_tests + f.unit_tests, "test", "No tests")}</td>
                <td>{f.tickets > 0 ? plural(f.tickets, "ticket") : <span className="quiet">None</span>}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div className="cards">
        <section className="card">
          <h3>Follow a control through the system</h3>
          <p>From the click to the database.</p>
          <Rows items={screens} render={(n) => <SymbolRow key={n.id} node={n} note="Play flow" noteTone="action" onClick={() => go({ view: "flow", id: n.id })} />} />
        </section>
        <section className="card">
          <h3>Designs</h3>
          <p>{drift.stale_implementations.length === 0 ? "No design is newer than its code." : `${plural(drift.stale_implementations.length, "design has", "designs have")} changed since the code did.`}</p>
          <div className="rows">
            {map.prototypes.map((p) => {
              const stale = drift.stale_implementations.some((s) => s.prototype_id === p.id);
              return (
                <Row key={p.id} group="interface" title={p.name} note={stale ? "Newer than code" : undefined} noteTone="warn" onClick={() => select(p.id)} />
              );
            })}
          </div>
        </section>
        {(cover.unmapped_ui_elements.length > 0 || cover.orphaned_feature_flags.length > 0) && (
          <section className="card">
            <h3>Not part of any feature</h3>
            <Rows items={[...cover.unmapped_ui_elements, ...cover.orphaned_feature_flags]} render={(n) => <div key={n} className="row static"><span className="row-title">{n}</span></div>} />
          </section>
        )}
      </div>
    </div>
  );
}
