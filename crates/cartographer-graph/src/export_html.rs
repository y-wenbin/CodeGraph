//! The Explorer as one HTML file that needs no server and loads nothing from elsewhere.

use crate::answer::{AnswerStatus, Caps, LeftOut};
use crate::arch_map::arch_map;
use crate::data_erd::data_erd_map;
use crate::explorer::full_graph;
use crate::product_queries::product_map;
use crate::project_files::replace_file;
use anyhow::Result;
use cartographer_store::GraphStore;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
struct IrDomain {
    id: String,
    name: String,
    node_count: i64,
    cohesion: f64,
    cx: f64,
    cy: f64,
    r: f64,
    color_idx: usize,
}

#[derive(Debug, Clone, Serialize)]
struct IrNode {
    id: String,
    name: String,
    kind: String,
    file: String,
    line: i64,
    domain: String,
    x: f64,
    y: f64,
    deg: usize,
    hub: bool,
}

#[derive(Debug, Clone, Serialize)]
struct OfflinePayload {
    title: String,
    status: AnswerStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    left_out: Option<LeftOut>,
    stats: OfflineStats,
    domains: Vec<IrDomain>,
    inter_domain: Vec<(String, String, usize)>,
    nodes: Vec<IrNode>,
    edges: Vec<(usize, usize, String, String)>,
    cycles: Vec<Vec<String>>,
    tables: Vec<OfflineStore>,
    events: Vec<OfflineStore>,
    features: Vec<OfflineFeature>,
}

/// `files` is the number in the graph. The others count what the page has.
#[derive(Debug, Clone, Serialize)]
struct OfflineStats {
    files: usize,
    nodes: usize,
    edges: usize,
    cycles: usize,
}

#[derive(Debug, Clone, Serialize)]
struct OfflineStore {
    name: String,
    writers: Vec<String>,
    readers: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
struct OfflineFeature {
    name: String,
    summary: String,
    code_count: usize,
    prototypes: usize,
    tickets: usize,
}

/// What is on the page, and what of the graph is not.
#[derive(Debug, Clone, Serialize)]
pub struct HtmlExportReport {
    pub path: String,
    pub bytes: usize,
    pub status: AnswerStatus,
    pub nodes_exported: usize,
    pub edges_exported: usize,
    pub domains_exported: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left_out: Option<LeftOut>,
}

/// So that a browser can draw the page
const MAX_SYMBOLS: usize = 1_500;
const MAX_LINKS: usize = 4_000;
const NEXT_STEP: &str = "Run `the-cartographer serve` to see the whole graph.";

/// The page, with every symbol already at its place.
pub fn render_offline_html(store: &GraphStore, title: &str) -> Result<String> {
    render(&payload(store, title)?)
}

fn payload(store: &GraphStore, title: &str) -> Result<OfflinePayload> {
    let fg = full_graph(store)?;
    let arch = arch_map(store, "domains", None)?;
    let erd = data_erd_map(store)?;
    let pmap = product_map(store, None)?;

    let mut mod_to_dom: HashMap<String, String> = HashMap::new();
    let mut dom_names: HashMap<String, String> = HashMap::new();
    let mut dom_cohesion: HashMap<String, f64> = HashMap::new();
    for c in &fg.communities {
        if c.level == 0 {
            dom_names.insert(c.id.clone(), c.name.clone());
            dom_cohesion.insert(c.id.clone(), c.cohesion);
        } else if let Some(ref parent) = c.parent_id {
            mod_to_dom.insert(c.id.clone(), parent.clone());
        }
    }

    let mut deg = vec![0usize; fg.nodes.len()];
    for (s, d, k, _) in &fg.edges {
        if k != "CONTAINS" && s != d {
            deg[*s] += 1;
            deg[*d] += 1;
        }
    }

    let mut caps = Caps::default();
    let is_file = |i: usize| matches!(fg.nodes[i].kind.as_str(), "file" | "module");
    // The page places symbols only, by their domain
    let (mut files, mut kept_indices): (Vec<usize>, Vec<usize>) = (0..fg.nodes.len()).partition(|&i| is_file(i));
    caps.cap("files", &mut files, 0);
    let all_symbols = kept_indices.clone();
    // The most connected symbols
    kept_indices.sort_by(|&a, &b| deg[b].cmp(&deg[a]).then_with(|| fg.nodes[a].id.cmp(&fg.nodes[b].id)));
    caps.cap("symbols", &mut kept_indices, MAX_SYMBOLS);
    kept_indices.sort_unstable();

    let domain_of = |idx: usize| {
        let module = fg.nodes[idx].module.as_ref();
        module.and_then(|m| mod_to_dom.get(m).or(Some(m))).cloned().unwrap_or_else(|| "dom::core".to_string())
    };
    let mut by_dom: HashMap<String, Vec<usize>> = HashMap::new();
    for &idx in &kept_indices {
        by_dom.entry(domain_of(idx)).or_default().push(idx);
    }

    let mut dom_keys: Vec<String> = by_dom.keys().cloned().collect();
    dom_keys.sort_by(|a, b| by_dom[b].len().cmp(&by_dom[a].len()).then_with(|| a.cmp(b)));

    // Domains on a circle, with the symbols of each in a spiral around its centre
    let dom_count = dom_keys.len().max(1);
    let ring_r = if dom_count == 1 { 0.0 } else { 220.0 + (dom_count as f64).sqrt() * 85.0 };
    let mut ir_domains: Vec<IrDomain> = Vec::with_capacity(dom_keys.len());
    let mut ir_nodes: Vec<IrNode> = Vec::with_capacity(kept_indices.len());
    let mut old_to_new: HashMap<usize, usize> = HashMap::with_capacity(kept_indices.len());

    let golden_angle = 2.399963229728653_f64;
    for (di, dk) in dom_keys.iter().enumerate() {
        let angle = (di as f64 / dom_count as f64) * TAU - std::f64::consts::FRAC_PI_2;
        let cx = if dom_count == 1 { 0.0 } else { angle.cos() * ring_r };
        let cy = if dom_count == 1 { 0.0 } else { angle.sin() * ring_r };
        let members = &by_dom[dk];
        let cluster_r = (36.0 + (members.len() as f64).sqrt() * 18.0).min(180.0);

        let dname = dom_names
            .get(dk)
            .cloned()
            .unwrap_or_else(|| dk.trim_start_matches("dom::").to_string());
        ir_domains.push(IrDomain {
            id: dk.clone(),
            name: dname.clone(),
            node_count: members.len() as i64,
            cohesion: dom_cohesion.get(dk).copied().unwrap_or(1.0),
            cx: (cx * 10.0).round() / 10.0,
            cy: (cy * 10.0).round() / 10.0,
            r: (cluster_r * 10.0).round() / 10.0,
            color_idx: di % 7,
        });

        // The most connected symbols go in the centre
        let mut sorted_m = members.clone();
        sorted_m.sort_by(|&a, &b| deg[b].cmp(&deg[a]).then_with(|| fg.nodes[a].name.cmp(&fg.nodes[b].name)));
        for (mi, &orig_idx) in sorted_m.iter().enumerate() {
            let frac = if sorted_m.len() <= 1 {
                0.0
            } else {
                ((mi as f64 + 0.5) / sorted_m.len() as f64).sqrt()
            };
            let a = mi as f64 * golden_angle;
            let nx = cx + a.cos() * frac * (cluster_r - 12.0).max(8.0);
            let ny = cy + a.sin() * frac * (cluster_r - 12.0).max(8.0);
            let n = &fg.nodes[orig_idx];
            let new_idx = ir_nodes.len();
            old_to_new.insert(orig_idx, new_idx);
            ir_nodes.push(IrNode {
                id: n.id.clone(),
                name: n.name.clone(),
                kind: n.kind.clone(),
                file: n.file.clone(),
                line: n.line,
                domain: dname.clone(),
                x: (nx * 10.0).round() / 10.0,
                y: (ny * 10.0).round() / 10.0,
                deg: deg[orig_idx],
                hub: n.hub,
            });
        }
    }

    // Containment is in the name and the file of a symbol
    let links = fg.edges.iter().filter(|(_, _, k, _)| k != "CONTAINS");
    let (mut to_itself, links): (Vec<_>, Vec<_>) = links.partition(|(s, d, ..)| s == d);
    let (mut of_files, between_symbols): (Vec<_>, Vec<_>) =
        links.into_iter().partition(|(s, d, ..)| is_file(*s) || is_file(*d));
    let (drawn, mut of_missing): (Vec<_>, Vec<_>) =
        between_symbols.into_iter().partition(|(s, d, ..)| old_to_new.contains_key(s) && old_to_new.contains_key(d));
    let mut ir_edges: Vec<(usize, usize, String, String)> =
        drawn.into_iter().map(|(s, d, k, p)| (old_to_new[s], old_to_new[d], k.clone(), p.clone())).collect();
    caps.cap("links_of_files", &mut of_files, 0);
    caps.cap("links_to_itself", &mut to_itself, 0);
    caps.cap("links", &mut of_missing, 0);
    caps.cap("links", &mut ir_edges, MAX_LINKS);
    let mut missing_domains: HashSet<String> = all_symbols.into_iter().map(domain_of).collect();
    missing_domains.retain(|domain| !by_dom.contains_key(domain));
    caps.cap("domains", &mut missing_domains.into_iter().collect::<Vec<_>>(), 0);
    // The map has a limit of its own
    let of_map = arch.left_out.and_then(|left_out| left_out.items.get("inter_domain_edges").copied());
    caps.omitted.extend(of_map.map(|count| ("inter_domain_edges".to_string(), count)));

    let status = AnswerStatus::from_reasons(caps.reason().as_slice());
    Ok(OfflinePayload {
        title: title.to_string(),
        status,
        left_out: caps.left_out(NEXT_STEP),
        stats: OfflineStats {
            files: arch.total_files,
            nodes: ir_nodes.len(),
            edges: ir_edges.len(),
            cycles: arch.circular_dependencies.len(),
        },
        domains: ir_domains,
        inter_domain: arch
            .inter_domain_edges
            .into_iter()
            .map(|e| (e.from, e.to, e.count))
            .collect(),
        nodes: ir_nodes,
        edges: ir_edges,
        cycles: arch.circular_dependencies,
        tables: erd
            .tables
            .into_iter()
            .map(|t| OfflineStore {
                name: t.name,
                writers: t.writers.into_iter().map(|w| w.symbol.name).collect(),
                readers: t.readers.into_iter().map(|r| r.symbol.name).collect(),
            })
            .collect(),
        events: erd
            .events
            .into_iter()
            .map(|ev| OfflineStore {
                name: ev.name,
                writers: ev.publishers.into_iter().map(|w| w.symbol.name).collect(),
                readers: ev.subscribers.into_iter().map(|r| r.symbol.name).collect(),
            })
            .collect(),
        features: pmap
            .features
            .into_iter()
            .map(|f| OfflineFeature {
                name: f.name,
                summary: f.summary,
                code_count: f.code_node_count,
                prototypes: f.prototypes.len(),
                tickets: f.tickets.len(),
            })
            .collect(),
    })
}

fn render(payload: &OfflinePayload) -> Result<String> {
    // `</script>` inside the data would end the script, and `<!--` would hide its real end
    let json = serde_json::to_string(payload)?.replace('<', "\\u003c");
    // In one pass, because the texts can contain the placeholders
    let (before, after) = OFFLINE_HTML_TEMPLATE.split_once("__DATA_JSON__").expect("the template has one");
    Ok([&before.replace("__TITLE__", &escape_html(&payload.title)), &json, after].concat())
}

/// Writes the page of [`render_offline_html`] to `out_path`.
pub fn export_offline_html_to_path(
    store: &GraphStore,
    title: &str,
    out_path: &Path,
) -> Result<HtmlExportReport> {
    let payload = payload(store, title)?;
    let html = render(&payload)?;
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    replace_file(out_path, &html)?;

    Ok(HtmlExportReport {
        path: out_path.to_string_lossy().to_string(),
        bytes: html.len(),
        status: payload.status,
        nodes_exported: payload.nodes.len(),
        edges_exported: payload.edges.len(),
        domains_exported: payload.domains.len(),
        left_out: payload.left_out,
    })
}

/// For text and for attributes in either kind of quotes. The page has the same as `esc`.
fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

const OFFLINE_HTML_TEMPLATE: &str = r##"<!doctype html>
<html lang="en" data-theme="dark">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>__TITLE__ — The Cartographer Offline Explorer</title>
<style>
:root{--bg:#0c162b;--panel:#15223c;--raised:#233352;--line:#31405d;--edge:#7081a0;--text:#e9edf5;--muted:#aab5c8;--action:#9ac5f3;--gaze:#f8e075;--good:#7dceab;--warn:#ecaf79;--danger:#ed9392;--p0:#5ba1e4;--p1:#c78a3b;--p2:#48b494;--p3:#b15357;--p4:#a775c6;--p5:#6f8420;--p6:#506cac}
:root[data-theme="light"]{--bg:#f5f3f5;--panel:#ffffff;--raised:#e8e6f0;--line:#d6d3e2;--edge:#7a7a9e;--text:#0b1b52;--muted:#515b82;--action:#2a49c9;--gaze:#9a5b00;--good:#14714f;--warn:#a8450b;--danger:#b3163c;--p0:#1470f9;--p1:#ad5720;--p2:#0a7e65;--p3:#dd2f84;--p4:#9148c1;--p5:#49ad1b;--p6:#9495da}
*{box-sizing:border-box}html,body{margin:0;height:100%;background:var(--bg);color:var(--text);font:14px/1.45 system-ui,-apple-system,sans-serif;overflow:hidden}
.app{display:grid;grid-template-rows:48px 1fr auto;height:100vh}
.note{margin:0;padding:6px 14px;background:var(--panel);border-top:1px solid var(--line);color:var(--muted);font-size:12px}
header{display:flex;align-items:center;gap:10px;padding:0 14px;background:var(--panel);border-bottom:1px solid var(--line)}
header h1{font-size:15px;margin:0;white-space:nowrap}
.tabs{display:flex;gap:4px;margin-left:8px}
.tabs button,.btn{background:var(--raised);color:var(--text);border:1px solid var(--line);border-radius:7px;padding:5px 10px;cursor:pointer;font-size:12px;font-weight:600}
.tabs button.on,.btn.primary{border-color:var(--action);color:var(--action)}
.spacer{flex:1}
#q{background:var(--bg);color:var(--text);border:1px solid var(--line);border-radius:7px;padding:5px 10px;width:220px;font-size:13px}
main{position:relative;overflow:hidden}
canvas{width:100%;height:100%;display:block}
.panel{position:absolute;top:12px;right:12px;width:310px;max-height:calc(100% - 24px);overflow:auto;background:var(--panel);border:1px solid var(--line);border-radius:12px;padding:14px;box-shadow:0 10px 30px #0006}
.panel h2{margin:0 0 6px;font-size:15px}
.muted{color:var(--muted);font-size:12px}
.page{height:100%;overflow:auto;padding:20px;display:grid;gap:16px;align-content:start;grid-template-columns:repeat(auto-fit,minmax(290px,1fr))}
.card{background:var(--panel);border:1px solid var(--line);border-radius:12px;padding:14px}
.card h3{margin:0 0 8px;font-size:14px}
.row{display:flex;justify-content:space-between;gap:8px;padding:5px 6px;border-radius:6px;cursor:pointer}
.row:hover{background:var(--raised)}
.pill{display:inline-block;padding:1px 7px;border-radius:99px;border:1px solid var(--line);font-size:11px;color:var(--muted)}
.mono{font-family:ui-monospace,Menlo,monospace;font-size:12px}
.hud{position:absolute;left:12px;bottom:12px;display:flex;gap:6px;background:var(--panel);border:1px solid var(--line);border-radius:10px;padding:4px}
.hidden{display:none!important}
</style>
</head>
<body>
<div class="app">
  <header>
    <h1>__TITLE__</h1>
    <span class="pill" id="meta"></span>
    <nav class="tabs" id="tabs">
      <button data-tab="map" class="on">Map</button>
      <button data-tab="arch">Architecture</button>
      <button data-tab="data">Data &amp; ERD</button>
      <button data-tab="health">Health</button>
      <button data-tab="product" id="tab-prod">Product</button>
    </nav>
    <div class="spacer"></div>
    <input id="q" type="search" placeholder="Search symbols, files…" />
    <button class="btn" id="btn-png">PNG</button>
    <button class="btn" id="btn-svg">SVG</button>
    <button class="btn" id="btn-theme">Theme</button>
  </header>
  <main>
    <canvas id="cv"></canvas>
    <div class="hud" id="hud">
      <button class="btn" id="z-out">−</button>
      <button class="btn" id="z-in">+</button>
      <button class="btn" id="z-fit">Fit</button>
    </div>
    <aside class="panel hidden" id="insp"></aside>
    <section class="page hidden" id="view-arch"></section>
    <section class="page hidden" id="view-data"></section>
    <section class="page hidden" id="view-health"></section>
    <section class="page hidden" id="view-product"></section>
  </main>
  <footer class="note hidden" id="left-out"></footer>
</div>
<script>
const DATA=__DATA_JSON__;
let COLORS=[];
function readColors(){COLORS=[0,1,2,3,4,5,6].map(i=>css("--p"+i))}
readColors();
const meta=document.getElementById("meta");
meta.textContent=`${DATA.stats.files} files · ${DATA.stats.nodes} symbols · ${DATA.stats.edges} links`;
if(DATA.left_out){
  const names={symbols:"symbols",files:"files",links:"links between symbols",links_of_files:"links of files",links_to_itself:"links of a symbol to itself",domains:"domains",inter_domain_edges:"links between domains"};
  const missing=Object.entries(DATA.left_out.items).map(([list,n])=>`${n} ${names[list]||list}`);
  const note=document.getElementById("left-out");
  note.classList.remove("hidden");
  note.textContent=`Not on this page: ${missing.join(", ")}. ${DATA.left_out.next_step.replaceAll("`","")}`;
}
if(!DATA.features.length)document.getElementById("tab-prod").classList.add("hidden");
const cv=document.getElementById("cv"),ctx=cv.getContext("2d"),insp=document.getElementById("insp"),qEl=document.getElementById("q");
let cam={x:0,y:0,s:1},sel=-1,hov=-1,drag=null,tab="map",query="";
const out=DATA.nodes.map(()=>[]),inc=DATA.nodes.map(()=>[]);
DATA.edges.forEach((e,i)=>{out[e[0]].push(i);inc[e[1]].push(i)});
function css(v){return getComputedStyle(document.documentElement).getPropertyValue(v).trim()}
function fit(){
  if(!DATA.nodes.length){cam={x:0,y:0,s:1};return}
  let x0=1e9,y0=1e9,x1=-1e9,y1=-1e9;
  for(const d of DATA.domains){x0=Math.min(x0,d.cx-d.r);y0=Math.min(y0,d.cy-d.r);x1=Math.max(x1,d.cx+d.r);y1=Math.max(y1,d.cy+d.r)}
  for(const n of DATA.nodes){x0=Math.min(x0,n.x);y0=Math.min(y0,n.y);x1=Math.max(x1,n.x);y1=Math.max(y1,n.y)}
  const w=cv.clientWidth||800,h=cv.clientHeight||600,bw=Math.max(80,x1-x0+80),bh=Math.max(80,y1-y0+80);
  cam.s=Math.min(w/bw,h/bh,2.5);cam.x=(x0+x1)/2;cam.y=(y0+y1)/2;draw();
}
function toWorld(sx,sy){return[(sx-cv.clientWidth/2)/cam.s+cam.x,(sy-cv.clientHeight/2)/cam.s+cam.y]}
function toScreen(wx,wy){return[(wx-cam.x)*cam.s+cv.clientWidth/2,(wy-cam.y)*cam.s+cv.clientHeight/2]}
function draw(){
  const dpr=Math.min(devicePixelRatio||1,2),w=cv.clientWidth||800,h=cv.clientHeight||600;
  if(cv.width!==Math.round(w*dpr)||cv.height!==Math.round(h*dpr)){cv.width=Math.round(w*dpr);cv.height=Math.round(h*dpr)}
  ctx.setTransform(dpr,0,0,dpr,0,0);ctx.fillStyle=css("--bg");ctx.fillRect(0,0,w,h);
  ctx.save();ctx.translate(w/2,h/2);ctx.scale(cam.s,cam.s);ctx.translate(-cam.x,-cam.y);
  const focus=sel>=0?sel:hov,lit=new Set();
  if(focus>=0){lit.add(focus);for(const ei of out[focus])lit.add(DATA.edges[ei][1]);for(const ei of inc[focus])lit.add(DATA.edges[ei][0])}
  const ql=query.toLowerCase();
  for(const d of DATA.domains){
    ctx.beginPath();ctx.arc(d.cx,d.cy,d.r,0,Math.PI*2);ctx.fillStyle=COLORS[d.color_idx]+"18";ctx.fill();
    ctx.strokeStyle=COLORS[d.color_idx]+"66";ctx.lineWidth=1.2/cam.s;ctx.stroke();
    ctx.fillStyle=css("--muted");ctx.font=`600 ${Math.max(10,12/cam.s)}px system-ui`;ctx.textAlign="center";
    ctx.fillText(d.name,d.cx,d.cy-d.r-6/cam.s);
  }
  ctx.lineWidth=0.9/cam.s;
  for(const e of DATA.edges){
    const a=DATA.nodes[e[0]],b=DATA.nodes[e[1]],hi=focus>=0&&(e[0]===focus||e[1]===focus);
    ctx.strokeStyle=hi?css("--gaze"):css("--edge");ctx.globalAlpha=hi?0.9:(focus>=0?0.06:0.22);
    if(e[3]==="AGENT_INFERRED"||e[3]==="INFERRED")ctx.setLineDash([4/cam.s,3/cam.s]);else ctx.setLineDash([]);
    ctx.beginPath();ctx.moveTo(a.x,a.y);ctx.lineTo(b.x,b.y);ctx.stroke();
  }
  ctx.setLineDash([]);
  for(let i=0;i<DATA.nodes.length;i++){
    const n=DATA.nodes[i],match=!ql||n.name.toLowerCase().includes(ql)||n.file.toLowerCase().includes(ql);
    const r=(n.hub?3.2:Math.min(9,3.2+Math.log2(1+n.deg)*1.2))/Math.sqrt(Math.max(0.5,cam.s));
    const dim=(focus>=0&&!lit.has(i))||!match;
    ctx.globalAlpha=dim?0.16:1;ctx.beginPath();ctx.arc(n.x,n.y,r,0,Math.PI*2);
    ctx.fillStyle=i===sel?css("--gaze"):COLORS[DATA.domains.findIndex(d=>d.name===n.domain)%7||0];ctx.fill();
    if(i===sel||i===hov||(ql&&match)||(cam.s>1.2&&n.deg>=3)){
      ctx.fillStyle=css("--text");ctx.font=`500 ${11/cam.s}px ui-monospace,monospace`;ctx.textAlign="left";
      ctx.fillText(n.name,n.x+r+3/cam.s,n.y+3/cam.s);
    }
  }
  ctx.restore();ctx.globalAlpha=1;
}
function hit(sx,sy){
  const[wx,wy]=toWorld(sx,sy),lim=14/cam.s;let best=-1,bd=lim;
  for(let i=0;i<DATA.nodes.length;i++){const d=Math.hypot(DATA.nodes[i].x-wx,DATA.nodes[i].y-wy);if(d<bd){bd=d;best=i}}
  return best;
}
function showInsp(i){
  sel=i;draw();
  if(i<0){insp.classList.add("hidden");return}
  const n=DATA.nodes[i];
  const callers=inc[i].map(ei=>DATA.nodes[DATA.edges[ei][0]]);
  const callees=out[i].map(ei=>DATA.nodes[DATA.edges[ei][1]]);
  const elsewhere=n.deg-callers.length-callees.length;
  insp.classList.remove("hidden");
  insp.innerHTML=`<h2>${esc(n.name)}</h2><div class="muted mono">${esc(n.kind)} · ${esc(n.file)}:${n.line}</div>`
    +`<p class="muted">Domain: ${esc(n.domain)} · Degree: ${n.deg}${n.hub?" · Utility hub":""}</p>`
    +`<h3>Upstream (${inc[i].length})</h3>`+callers.map(c=>`<div class="row" data-id="${esc(c.id)}"><span>${esc(c.name)}</span><span class="muted">${esc(c.file)}</span></div>`).join("")
    +`<h3>Downstream (${out[i].length})</h3>`+callees.map(c=>`<div class="row" data-id="${esc(c.id)}"><span>${esc(c.name)}</span><span class="muted">${esc(c.file)}</span></div>`).join("")
    +(elsewhere>0?`<p class="muted">${elsewhere} more links are not on this page.</p>`:"");
  insp.querySelectorAll(".row[data-id]").forEach(el=>el.onclick=()=>{const j=DATA.nodes.findIndex(x=>x.id===el.dataset.id);if(j>=0)showInsp(j)});
}
function esc(s){return String(s).replace(/&/g,"&amp;").replace(/</g,"&lt;").replace(/>/g,"&gt;").replace(/"/g,"&quot;").replace(/'/g,"&#39;")}
cv.onpointerdown=e=>{drag={x:e.clientX,y:e.clientY,cx:cam.x,cy:cam.y,moved:false};cv.setPointerCapture(e.pointerId)};
cv.onpointermove=e=>{
  const r=cv.getBoundingClientRect();
  if(drag){const dx=e.clientX-drag.x,dy=e.clientY-drag.y;if(Math.hypot(dx,dy)>3)drag.moved=true;cam.x=drag.cx-dx/cam.s;cam.y=drag.cy-dy/cam.s;draw()}
  else{const h=hit(e.clientX-r.left,e.clientY-r.top);if(h!==hov){hov=h;cv.style.cursor=h>=0?"pointer":"grab";draw()}}
};
cv.onpointerup=e=>{
  if(drag&&!drag.moved){const r=cv.getBoundingClientRect();showInsp(hit(e.clientX-r.left,e.clientY-r.top))}
  drag=null;
};
cv.onwheel=e=>{e.preventDefault();const f=e.deltaY<0?1.15:1/1.15;cam.s=Math.min(8,Math.max(0.15,cam.s*f));draw()};
document.getElementById("z-in").onclick=()=>{cam.s=Math.min(8,cam.s*1.3);draw()};
document.getElementById("z-out").onclick=()=>{cam.s=Math.max(0.15,cam.s/1.3);draw()};
document.getElementById("z-fit").onclick=fit;
qEl.oninput=()=>{query=qEl.value.trim();draw()};
document.getElementById("btn-theme").onclick=()=>{const r=document.documentElement;r.dataset.theme=r.dataset.theme==="dark"?"light":"dark";readColors();draw()};
document.getElementById("btn-png").onclick=()=>{const a=document.createElement("a");a.href=cv.toDataURL("image/png");a.download=`${DATA.title}-cartographer.png`;a.click()};
document.getElementById("btn-svg").onclick=()=>{
  const parts=[`<svg xmlns="http://www.w3.org/2000/svg" viewBox="-600 -600 1200 1200" style="background:${css("--bg")}">`];
  for(const d of DATA.domains)parts.push(`<circle cx="${d.cx}" cy="${d.cy}" r="${d.r}" fill="${COLORS[d.color_idx]}22" stroke="${COLORS[d.color_idx]}"/><text x="${d.cx}" y="${d.cy-d.r-6}" text-anchor="middle" fill="${css("--muted")}" font-size="12">${esc(d.name)}</text>`);
  for(const e of DATA.edges){const a=DATA.nodes[e[0]],b=DATA.nodes[e[1]];parts.push(`<line x1="${a.x}" y1="${a.y}" x2="${b.x}" y2="${b.y}" stroke="${css("--edge")}" stroke-opacity="0.3"/>`)}
  for(const n of DATA.nodes)parts.push(`<circle cx="${n.x}" cy="${n.y}" r="3.5" fill="${css("--action")}"><title>${esc(n.name)} (${esc(n.file)}:${n.line})</title></circle>`);
  parts.push("</svg>");
  const blob=new Blob([parts.join("")],{type:"image/svg+xml"});const a=document.createElement("a");a.href=URL.createObjectURL(blob);a.download=`${DATA.title}-cartographer.svg`;a.click();
};
function renderTabs(){
  document.getElementById("view-arch").innerHTML=DATA.domains.map(d=>`<div class="card"><h3>${esc(d.name)}</h3><div class="muted">${d.node_count} symbols · cohesion ${d.cohesion}</div></div>`).join("")
    +`<div class="card"><h3>Inter-domain dependencies</h3>`+DATA.inter_domain.map(([f,t,c])=>`<div class="row"><span class="mono">${esc(f)} → ${esc(t)}</span><span class="pill">${c}</span></div>`).join("")+`</div>`;
  document.getElementById("view-data").innerHTML=(DATA.tables.length||DATA.events.length)?
    DATA.tables.map(t=>`<div class="card"><h3>Table: ${esc(t.name)}</h3><div class="muted">Writers: ${esc(t.writers.join(", ")||"none")}</div><div class="muted">Readers: ${esc(t.readers.join(", ")||"none")}</div></div>`).join("")
    +DATA.events.map(ev=>`<div class="card"><h3>Event: ${esc(ev.name)}</h3><div class="muted">Publishers: ${esc(ev.writers.join(", ")||"none")}</div><div class="muted">Subscribers: ${esc(ev.readers.join(", ")||"none")}</div></div>`).join("")
    :`<div class="card"><h3>No SQL tables or events detected</h3></div>`;
  document.getElementById("view-health").innerHTML=`<div class="card"><h3>Circular dependencies (${DATA.cycles.length})</h3>`
    +(DATA.cycles.length?DATA.cycles.map(c=>`<div class="mono">${esc(c.join(" → "))}</div>`).join(""):`<div class="muted">Zero circular imports detected.</div>`)+`</div>`;
  document.getElementById("view-product").innerHTML=DATA.features.map(f=>`<div class="card"><h3>${esc(f.name)}</h3><div class="muted">${esc(f.summary)}</div><div class="muted">${f.code_count} code · ${f.prototypes} designs · ${f.tickets} tickets</div></div>`).join("");
}
document.querySelectorAll("#tabs button").forEach(btn=>btn.onclick=()=>{
  tab=btn.dataset.tab;
  document.querySelectorAll("#tabs button").forEach(b=>b.classList.toggle("on",b===btn));
  cv.classList.toggle("hidden",tab!=="map");
  document.getElementById("hud").classList.toggle("hidden",tab!=="map");
  if(tab!=="map")insp.classList.add("hidden");
  for(const v of["arch","data","health","product"])document.getElementById("view-"+v).classList.toggle("hidden",tab!==v);
  if(tab==="map")draw();
});
addEventListener("resize",draw);renderTabs();fit();
</script>
</body>
</html>"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_is_escaped_for_the_place_it_goes_to() {
        let store = GraphStore::open_in_memory().unwrap();
        let title = r#"</title><img src=x onerror="a()" alt='b'> <!--<script> __DATA_JSON__ \"#;
        let html = render_offline_html(&store, title).unwrap();
        // Text of an element
        let shown = "&lt;/title&gt;&lt;img src=x onerror=&quot;a()&quot; alt=&#39;b&#39;&gt; &lt;!--&lt;script&gt; __DATA_JSON__ \\";
        assert!(html.contains(&format!("<title>{shown} — ")) && html.contains(&format!("<h1>{shown}</h1>")));
        // Script
        let json = html.lines().find_map(|line| line.strip_prefix("const DATA=")?.strip_suffix(';')).unwrap();
        assert!(!json.contains('<'), "{json}");
        assert_eq!(serde_json::from_str::<serde_json::Value>(json).unwrap()["title"], title);
    }

    /// The page builds HTML and SVG from `${…}`. What isn't escaped there has to be a number or a color.
    #[test]
    fn the_script_escapes_every_text_that_becomes_markup() {
        const SAFE: [&str; 24] = [
            "n.line", "n.deg", "inc[i].length", "out[i].length", "d.node_count", "d.cohesion", "c", "f.code_count",
            "f.prototypes", "f.tickets", "DATA.cycles.length", "d.cx", "d.cy", "d.r", "d.cy-d.r-6", "a.x", "a.y",
            "b.x", "b.y", "n.x", "n.y", "COLORS[d.color_idx]", r#"n.hub?" · Utility hub":"""#, "elsewhere",
        ];
        let markup = OFFLINE_HTML_TEMPLATE.lines().filter(|line| line.contains("`<"));
        let mut seen = 0;
        for value in markup.flat_map(|line| line.split("${").skip(1)).map(|rest| rest.split('}').next().unwrap()) {
            seen += 1;
            assert!(value.starts_with("esc(") || value.starts_with("css(") || SAFE.contains(&value), "{value}");
        }
        assert!(seen > 40, "{seen}");
    }
}
