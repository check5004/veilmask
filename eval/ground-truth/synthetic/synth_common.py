FONTS = '<link href="https://fonts.googleapis.com/css2?family=Noto+Sans+JP:wght@400;500;700&family=BIZ+UDPGothic:wght@400;700&family=M+PLUS+1+Code:wght@400;600&family=Noto+Serif+JP:wght@400;700&family=Zen+Kaku+Gothic+New:wght@400;700&display=block" rel="stylesheet">'
P = {
 'home':'M3 11l9-8 9 8v10h-6v-6H9v6H3z','cart':'M3 4h3l2 11h11l2-8H7M9 20a1.5 1.5 0 1 0 0 .1M18 20a1.5 1.5 0 1 0 0 .1',
 'users':'M9 11a4 4 0 1 0 0-.1M2 21c0-4 3-6 7-6s7 2 7 6M17 11a3 3 0 1 0 0-.1M18 15c3 0 5 2 5 5',
 'chart':'M4 20V10M10 20V4M16 20v-7M22 20H2','gear':'M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM12 2v3M12 19v3M2 12h3M19 12h3M5 5l2 2M17 17l2 2M5 19l2-2M17 7l2-2',
 'bell':'M6 16V11a6 6 0 0 1 12 0v5l2 2H4zM10 21h4','search':'M10 3a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM15 15l6 6',
 'mail':'M3 5h18v14H3zM3 6l9 7 9-7','star':'M12 3l3 6 6 1-4.5 4 1 6-5.5-3-5.5 3 1-6L3 10l6-1z','trash':'M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13',
 'clip':'M16 7l-7 7a2 2 0 0 0 3 3l7-7a4 4 0 0 0-6-6l-7 7a6 6 0 0 0 8 8l6-6','box':'M3 7l9-4 9 4v10l-9 4-9-4zM3 7l9 4 9-4M12 11v10',
 'doc':'M6 2h9l5 5v15H6zM14 2v6h6','yen':'M6 3l6 8 6-8M12 11v10M7 13h10M7 17h10','truck':'M2 6h12v10H2zM14 9h4l3 4v3h-7M6 19a2 2 0 1 0 0-.1M17 19a2 2 0 1 0 0-.1',
 'filter':'M3 4h18l-7 9v6l-4 2v-8z','down':'M12 4v12M6 10l6 6 6-6M4 20h16','plus':'M12 5v14M5 12h14','more':'M5 12h.01M12 12h.01M19 12h.01',
 'lock':'M6 11h12v10H6zM8 11V7a4 4 0 0 1 8 0v4','hash':'M5 9h14M5 15h14M10 3L8 21M16 3l-2 18','smile':'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM8 14s1.5 2 4 2 4-2 4-2M9 9h.01M15 9h.01',
 'cal':'M3 5h18v16H3zM3 10h18M8 3v4M16 3v4','folder':'M3 6h7l2 2h9v11H3z','git':'M6 3v12M6 15a3 3 0 1 0 0 .1M18 9a3 3 0 1 0 0-.1M18 12c0 3-6 3-12 3',
 'bug':'M8 8h8v9a4 4 0 0 1-8 0zM4 12h4M16 12h4M5 7l3 2M19 7l-3 2M5 19l3-2M19 19l-3-2','refresh':'M20 12a8 8 0 1 1-3-6M20 4v5h-5',
 'phone':'M5 3h4l2 5-3 2a11 11 0 0 0 6 6l2-3 5 2v4a2 2 0 0 1-2 2A17 17 0 0 1 3 5a2 2 0 0 1 2-2z','print':'M6 9V3h12v6M6 18H3v-7h18v7h-3M6 14h12v7H6z',
 'eye':'M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z','check':'M4 12l5 5L20 6','x':'M6 6l12 12M18 6L6 18',
 'shield':'M12 2l8 4v6c0 5-3.5 8.5-8 10-4.5-1.5-8-5-8-10V6z','cloud':'M7 18a5 5 0 1 1 1-9.9A6 6 0 0 1 19 10a4 4 0 0 1 0 8z','wifi':'M2 9a15 15 0 0 1 20 0M5 13a10 10 0 0 1 14 0M8.5 16.5a5 5 0 0 1 7 0M12 20h.01',
}
def ic(n, s=18, c='currentColor', w=2):
    return f'<svg width="{s}" height="{s}" viewBox="0 0 24 24" fill="none" stroke="{c}" stroke-width="{w}" stroke-linecap="round" stroke-linejoin="round" style="vertical-align:middle;flex:none"><path d="{P[n]}"/></svg>'
def av(t, bg):
    return f'<span style="display:inline-grid;place-items:center;width:30px;height:30px;border-radius:50%;background:{bg};color:#fff;font-weight:700;font-size:13px;flex:none">{t}</span>'
def page(body, css='', font="'Noto Sans JP'"):
    return f'''<!DOCTYPE html><html lang="ja"><head><meta charset="utf-8">{FONTS}<style>
*{{box-sizing:border-box}}body{{margin:0;font-family:{font},sans-serif;font-size:14px;color:#1f2933}}
table{{border-collapse:collapse;width:100%}}th,td{{text-align:left;padding:8px 10px;border-bottom:1px solid #e4e7eb;white-space:nowrap}}th{{font-weight:500;color:#616e7c;font-size:12px;background:#f5f7fa}}
.side{{background:#1f2937;color:#cbd2d9;width:210px;padding:14px 10px;display:flex;flex-direction:column;gap:4px}}.side a{{display:flex;gap:10px;align-items:center;padding:8px 10px;border-radius:6px;color:inherit;text-decoration:none}}.side a.on{{background:#374151;color:#fff}}
.top{{display:flex;align-items:center;gap:14px;padding:10px 18px;border-bottom:1px solid #e4e7eb;background:#fff}}.badge{{display:inline-block;padding:2px 8px;border-radius:10px;font-size:12px}}
.btn{{display:inline-flex;gap:6px;align-items:center;padding:6px 12px;border:1px solid #cbd2d9;border-radius:6px;background:#fff;font-size:13px}}.pri{{background:#2563eb;color:#fff;border-color:#2563eb}}
{css}</style></head><body>{body}</body></html>'''
