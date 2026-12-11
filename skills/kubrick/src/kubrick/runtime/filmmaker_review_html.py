"""Render a self-contained offline HTML page for filmmaker review rows."""

import html


def render_review(rows):
    def esc(v):
        return html.escape(str(v), quote=True)

    cards = []
    for row in rows:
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
        video = ""
        if row.get("media"):
            video = f'<video controls preload="metadata" src="{esc(row["media"])}"></video>'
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
            if video and issue["t_start"] is not None:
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
        cards.append(
            f"<article><h2>{esc(row['shot_id'])} · {esc(row['decision'])}</h2>"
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
            + "</article>"
        )
    return (
        '<!doctype html><meta charset="utf-8"><title>Kubrick shot review</title>'
        '<meta name="viewport" content="width=device-width, initial-scale=1">'
        "<style>body{background:#f5f1e7;color:#1e2526;font:16px system-ui;margin:4vw auto;"
        "max-width:64rem;padding:0 1rem}main{display:grid;gap:1rem}"
        "article{background:white;padding:1rem;border-top:4px solid #34545a}"
        ".boards{display:grid;grid-auto-flow:column;grid-auto-columns:minmax(0,1fr);gap:.75rem}"
        "figure{margin:0}img,video{width:100%;max-height:28rem;object-fit:contain}"
        "figcaption{font-size:.875em}h3{font-size:1em}button{font:inherit}</style>"
        "<h1>Shot review</h1>"
        "<p>Proposed editorial handoff. Spend authority is unevaluated.</p><main>"
        + "".join(cards)
        + """</main><script>
for (const button of document.querySelectorAll('button[data-seek]')) {
  button.addEventListener('click', () => {
    const video = button.closest('article').querySelector('video');
    const seek = () => { video.currentTime = Number(button.dataset.seek); };
    if (video.readyState) seek();
    else {
      video.addEventListener('loadedmetadata', seek, {once: true});
      video.load();
    }
    video.focus();
  });
}
</script>"""
    )
