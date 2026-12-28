import type { ReactNode } from "react";
import { Command, Problem, Rows, SymbolRow, Waiting } from "../components/bits";
import { Icon, type IconName } from "../components/Icon";
import { isMark, kindLabel, mostUsed, suggestions } from "../model";
import { plural, useApp } from "../shell";
import { useBases } from "./ChangesView";

const OFFERED = 3;
/** Kinds a newcomer would recognise from using the product. */
const PRODUCT_KINDS = ["ui_element", "ui_surface", "feature", "prototype"];

/** Three questions, each leading to the view that answers it. */
export function StartView() {
  const { model, caps, go, find } = useApp();
  const symbols = model.nodes.filter(isMark).length;
  const product = PRODUCT_KINDS.filter((k) => caps?.counts[k]).map((k) => plural(caps!.counts[k], kindLabel(k).toLowerCase()));
  const flows = suggestions(model, OFFERED);
  const relied = mostUsed(model, OFFERED);
  return (
    <div className="page start">
      <header>
        <h1>What do you want to know?</h1>
        <button type="button" className="btn" onClick={() => go({ view: "map" })}><Icon name="map" size={16} /> See all {plural(symbols, "symbol")} on the map</button>
      </header>
      <div className="questions">
        <Question icon="flow" asks="What does this feature do?" how="Pick where it starts and follow what runs, step by step.">
          <p className="quiet">
            {product.length > 0 ? `Found here: ${product.join(", ")}.` : "No screens, buttons, features or designs were found here, so start from a function or a route."}
          </p>
          {flows.length > 0 ? (
            <>
              <button type="button" className="btn" onClick={() => find("flow")}>Choose where it starts</button>
              <Rows items={flows} render={(n) => <SymbolRow key={n.id} node={n} onClick={() => go({ view: "flow", id: n.id })} />} />
            </>
          ) : <p>Nothing here calls anything else yet, so there is no flow to follow.</p>}
        </Question>
        <Question icon="impact" asks="What breaks if I change this?" how="Pick what you plan to change and see what depends on it, and which tests reach it.">
          {relied.length > 0 ? (
            <>
              <button type="button" className="btn" onClick={() => find("impact")}>Choose what to change</button>
              <Rows items={relied} render={({ node, users }) => <SymbolRow key={node.id} node={node} note={`Used by ${users}`} onClick={() => go({ view: "impact", id: node.id })} />} />
            </>
          ) : <p>Nothing here is used by anything else yet, so a change has nothing to reach.</p>}
        </Question>
        <Question icon="changes" asks="What changed in this branch?" how="Compare the links in the code with an earlier point.">
          <Comparisons />
        </Question>
      </div>
    </div>
  );
}

function Question({ icon, asks, how, children }: { icon: IconName; asks: string; how: string; children: ReactNode }) {
  return (
    <section className="card">
      <h2><Icon name={icon} size={20} /> {asks}</h2>
      <p>{how}</p>
      {children}
    </section>
  );
}

/** Branches first: they are what "this branch" is measured against. */
function Comparisons() {
  const { caps, go } = useApp();
  const bases = useBases();
  if (bases.state === "error") return <Problem error={bases.error} onRetry={bases.retry} />;
  if (bases.state === "loading") return <Waiting what="branches and snapshots" />;
  const { gitRefs, snapshots } = bases.data;
  // Older commits are listed under their own hash; Changes offers those.
  const named = gitRefs.filter((r) => r.name !== r.sha).map((r) => ({ base: `git:${r.name}`, name: r.label }));
  const previous = "git:HEAD~1";
  const offers = [
    ...named.filter((r) => r.base !== previous),
    ...snapshots.map((s) => ({ base: `snapshot:${s.name}`, name: `Snapshot ${s.name}` })),
    ...named.filter((r) => r.base === previous),
  ].slice(0, OFFERED);
  if (offers.length === 0) {
    return (
      <>
        <p>{caps?.has_git ? "There is no earlier commit, branch" : "This project has no git history"} or saved snapshot to compare with. Save one now, and this will show what changes after it.</p>
        <Command text="the-cartographer snapshot baseline" />
      </>
    );
  }
  return (
    <>
      <button type="button" className="btn" onClick={() => go({ view: "changes", base: offers[0].base })}>See what changed</button>
      <div className="rows">
        {offers.map((o) => (
          <button key={o.base} type="button" className="row" title={o.name} onClick={() => go({ view: "changes", base: o.base })}>
            <Icon name="changes" size={15} /><span className="row-title">{o.name}</span>
          </button>
        ))}
      </div>
    </>
  );
}
