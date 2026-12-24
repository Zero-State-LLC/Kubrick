"""Render a self-contained offline HTML page for filmmaker review rows."""

import html


def render_review(rows, queue=()):
    def esc(v):
        return html.escape(str(v), quote=True)

    cards = []
    positions = {r["shot_id"]: i for i, r in enumerate(rows)}
    tasks = []
    for task in queue:
        shot = task["shot_id"]
        price = task["regeneration_credits"]
        estimate = "cost unknown" if price is None else f"estimated {price} video credits"
        tasks.append(
            f'<li><a href="#shot-{positions[shot]}">{esc(shot)}</a> · {esc(task["state"])} · '
            f"{len(task['recheck_if_changed'])} downstream · {esc(estimate)}</li>"
        )
    queue_html = "<h3>Suggested review order</h3><ol>" + "".join(tasks) + "</ol>" if tasks else ""
    for index, row in enumerate(rows):
        expected = row["expected"]
        comparison = row.get("board_comparison")

        def board_image(label, path, empty):
            body = (
                f'<img src="{esc(path)}" alt="{label} for {esc(row["shot_id"])}">'
                if path
                else f"<p>{empty}</p>"
            )
            return f"<figure>{body}<figcaption>{label}</figcaption></figure>"

        boards = []
        if comparison:
            absent = (
                "Prior board unavailable or changed."
                if comparison["status"] == "unverified"
                else "No prior board supplied."
            )
            boards.append(board_image("Prior board", comparison.get("prior_image"), absent))
        boards.append(
            board_image(
                "Revised board" if comparison else "Board",
                row.get("image"),
                "No verified board file available.",
            )
        )
        takes = []
        previous = (row.get("take_comparison") or {}).get("prior_media")
        for label, src, attr in (
            ("Prior take", previous, ""),
            ("Current take", row.get("media"), " data-current"),
        ):
            if src:
                takes.append(
                    f'<figure><video{attr} controls preload="metadata" aria-label="{label}" '
                    f'src="{esc(src)}"></video><figcaption>{label}</figcaption></figure>'
                )
        if (row.get("take_comparison") or {}).get("status") == "unverified":
            takes.append("<p>Prior take unavailable or changed.</p>")
        video = '<div class="takes">' + "".join(takes) + "</div>" if takes else ""
        details = "".join(
            f"<li>{esc(k)}: {esc(v.get('status'))} · {esc(v.get('detail'))}</li>"
            if isinstance(v, dict)
            else f"<li>{esc(k)}: {esc(v)}</li>"
            for k, v in row["observed"].items()
        )
        gaps = "".join(
            f"<li>{esc(g['status'])} · {esc(g['field'])}. {esc(g['action'])}</li>"
            for g in row["evidence_gaps"]
        )
        history = "".join(
            f"<li>{esc(e['status'])} · {esc(e['decision'])} · {esc(e['recorded_at'])}. "
            f"{esc(e['note'])}</li>"
            for e in row.get("editor_decisions", [])
        )
        repairs = []
        for issue in row["issues"]:
            timing = (
                "untimed"
                if issue["t_start"] is None
                else f"{issue['t_start']:g} to {issue['t_end']:g} s"
            )
            jump = ""
            if row.get("media") and issue["t_start"] is not None:
                jump = (
                    f' <button type="button" data-seek="{esc(issue["t_start"])}">'
                    f"Jump to {esc(issue['t_start'])} s</button>"
                )
            repairs.append(
                f"<li>{esc(issue['hold_id'])} ({esc(timing)}). {esc(issue['repair'])}{jump}</li>"
            )
        provenance = " · ".join(
            str(row[key]) for key in ("source", "crop", "check_version", "observed_at") if row[key]
        )
        board_check = row["board"].get("file_check")
        repair_list = (
            f"<h3>Repair {esc(row['repair_state'])}</h3><ul>{''.join(repairs)}</ul>"
            if repairs
            else ""
        )
        continuity = row.get("continuity", {})
        scope = continuity.get("scope", {})
        follow = ", ".join(continuity.get("recheck_if_changed", [])) or "No linked shots"
        parents = ", ".join(x["shot_id"] for x in continuity.get("sources", [])) or "None"
        locks = " · ".join(
            f"{key}: {value}"
            for key, value in scope.items()
            if key in ("cast", "props", "wardrobe", "location", "view") and value
        )
        stale = "true" if row.get("needs_recheck") else "false"
        alert = (
            '<p class="flag">Recheck the prior decision. Evidence changed.</p>'
            if (row.get("needs_recheck"))
            else ""
        )
        change = row.get("change", "initial")
        cards.append(
            f'<article id="shot-{index}" data-shot="{esc(row["shot_id"])}" '
            f'data-state="{esc(row["decision"])}" data-change="{esc(change)}" data-stale="{stale}" '
            f'data-revision="{esc(row["review_revision"])}">'
            f'<div class="meta">{index + 1:02d} / {len(rows):02d} · {esc(change.upper())}</div>'
            f"{alert}<h2>{esc(row['shot_id'])} · {esc(row['decision'])}</h2>"
            f'<div class="boards">{"".join(boards)}</div>{video}'
            f"<p>{esc(expected['cause'])}</p><p>{esc(expected['state_change'])}</p>"
            f"<h3>Visible locks</h3><p>{esc(' / '.join(expected['visible_locks']))}</p>"
            f"<h3>Observed · {esc(row['mode'])}</h3><ul>{details}</ul>"
            f"<p>{esc(provenance or 'Source unknown')}</p>"
            f"<p>Board evidence: {esc(row['board']['carrier'])}</p>"
            + (f"<p>Board file check: {esc(board_check)}</p>" if board_check else "")
            + f"<p>Take evidence: {esc(row['take_mode'] or 'unverified')}</p>"
            + (f"<h3>Evidence to resolve</h3><ul>{gaps}</ul>" if gaps else "")
            + repair_list
            + (f"<h3>Editor decision history</h3><ol>{history}</ol>" if history else "")
            + f"<h3>Continuity</h3><p>{esc(locks)}</p><p>Depends on {esc(parents)}"
            + f"<br>Recheck if changed · {esc(follow)}</p>"
            + "<fieldset><legend>Editor proposal</legend><label>Action <select>"
            + '<option value="">No change</option><option value="review">Review</option>'
            + '<option value="repair">Repair</option><option value="proceed">Proceed</option>'
            + '</select></label><input aria-label="Decision reason" placeholder="Reason" '
            + 'maxlength="2000"></fieldset></article>'
        )
    counts = {
        key: sum(row["decision"] == key for row in rows) for key in ("review", "repair", "proceed")
    }
    return (
        '<!doctype html><html lang="en"><meta charset="utf-8"><title>Kubrick shot review</title>'
        '<meta name="viewport" content="width=device-width, initial-scale=1">'
        """<style>
:root{color-scheme:light;--ink:#142f31;--paper:#f3f3ec;--line:#cfd9d3}
*{box-sizing:border-box}body{margin:0;background:var(--paper);color:var(--ink);
font:16px/1.5 system-ui,sans-serif}main,header{max-width:78rem;padding:1.5rem;margin:auto}
header{padding-top:2.5rem}header>small,.meta{font:600 .8rem monospace;letter-spacing:.1em}
h1,h2{font-family:Georgia,serif;line-height:1.1;margin:.5em 0;font-weight:500}
h1{font-size:clamp(2.5rem,6vw,5rem)}h2{font-size:2rem}h3{font-size:1rem;margin:1.2em 0 .25em}
main{display:grid;gap:1.75rem;padding-top:0}article{background:white;padding:clamp(1rem,3vw,2rem);
border:1px solid var(--line);border-radius:.65rem;min-width:0;overflow-wrap:anywhere}
article[data-state=review]{border-top:5px solid #a56619}
article[data-state=repair]{border-top:5px solid #ae4531}
article[data-state=proceed]{border-top:5px solid #217767}
.boards,.takes,.notes{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,19rem),1fr));
gap:1rem}figure{margin:0}img,video{display:block;width:100%;max-height:28rem;object-fit:contain;
background:#101b1c;border-radius:.3rem}figcaption{font-size:.9rem;padding:.5rem 0}
nav,fieldset{display:flex;align-items:center;gap:.75rem;flex-wrap:wrap}
fieldset{border:1px solid var(--line);border-radius:.4rem;margin:1.25em 0 0;min-width:0}
button,select,input{font:inherit;color:inherit;border-radius:.3rem;border:1px solid #738c88;
background:white;padding:.45em .75em;max-width:100%}
input{flex:1;min-width:10em}button{background:var(--ink);color:white;cursor:pointer}
button:hover{background:#24595a}:focus-visible{outline:3px solid #007889;outline-offset:3px}
ul,ol{padding-left:1.35rem;margin:.5em 0}.flag{font-weight:600;color:#98381a}
a{color:#005b63}output{display:block;margin:.8rem 0}
</style><header><small>KUBRICK &nbsp; / &nbsp; EDITORIAL</small>
<h1>Shot review</h1>
<p>Proposed editorial handoff. Spend authority is unevaluated.</p>"""
        + f"<p>{counts['review']} to review &nbsp; · &nbsp; {counts['repair']} to repair"
        f" &nbsp; · &nbsp; {counts['proceed']} to proceed</p>"
        + queue_html
        + """<nav aria-label="Shot tools"><label>Show <select id="filter">
<option value="all">All shots</option><option value="changed">Changed or added</option>
<option value="review">Needs review</option><option value="repair">Repairs</option>
<option value="stale">Recheck decisions</option></select></label>
<button id="save" type="button">Download decisions</button></nav>
<p>Choose an action and give a reason. Download before closing. Import the JSON on the next review
with <code>--decision-file</code>. Decisions remain proposals.</p>
<output id="status" aria-live="polite"></output></header><main>"""
        + "".join(cards)
        + """</main><script>
const cards = [...document.querySelectorAll('article')];
const filter = document.getElementById('filter');
const message = document.getElementById('status');
filter.onchange = () => {
  let count = 0;
  for (const card of cards) {
    const d = card.dataset, key = filter.value;
    card.hidden = !(key === 'all' || d.state === key ||
        (key === 'changed' && ['changed','added'].includes(d.change)) ||
        (key === 'stale' && d.stale === 'true'));
    if (card.hidden) card.querySelectorAll('video').forEach(v => v.pause());
    else count++;
  }
  message.textContent = count + ' of ' + cards.length + ' shots shown';
};
for (const link of document.querySelectorAll('a[href^="#shot-"]')) {
  link.onclick = () => { filter.value = 'all'; filter.onchange(); };
}
document.getElementById('save').onclick = () => {
  const decisions = [];
  for (const card of cards) {
    const action = card.querySelector('select').value;
    const note = card.querySelector('input').value.trim();
    if (!action && !note) continue;
    if (!action || !note) {
      filter.value = 'all'; filter.onchange();
      message.textContent = 'Choose an action and enter a reason for ' + card.dataset.shot;
      card.querySelector(action ? 'input' : 'select').focus(); return;
    }
    decisions.push({shot_id:card.dataset.shot,review_revision:card.dataset.revision,action,note});
  }
  if (!decisions.length) { message.textContent = 'No new decisions yet.'; return; }
  const blob = new Blob([JSON.stringify({version:1,decisions},null,2)],{type:'application/json'});
  const a = document.createElement('a');
  a.href = URL.createObjectURL(blob); a.download = 'kubrick-decisions.json'; a.click();
  setTimeout(() => URL.revokeObjectURL(a.href),2000);
  message.textContent = 'Prepared ' + decisions.length + ' proposed decisions.';
};
for (const button of document.querySelectorAll('button[data-seek]')) {
  button.addEventListener('click', () => {
    const video = button.closest('article').querySelector('video[data-current]');
    const seek = () => { video.currentTime = Number(button.dataset.seek); };
    if (video.readyState) seek();
    else {
      video.addEventListener('loadedmetadata', seek, {once: true});
      video.load();
    }
    video.focus();
  });
}
</script></html>"""
    )
