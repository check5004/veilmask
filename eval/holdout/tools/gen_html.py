"""Ask Gemini to write fictitious business screens as HTML (held-out test set).
usage: OPENROUTER_API_KEY=... python3 gen_html.py <workdir>   (writes <workdir>/html/hNN.html)
Then render with ../../ground-truth/synthetic/render_synth.js and annotate with ../../ground-truth/tools/annotate.py."""
import json, os, sys, urllib.request, time
W = sys.argv[1] if len(sys.argv) > 1 else "work"
os.makedirs(f"{W}/html", exist_ok=True)
specs = [
 ("h01","en","customer support ticket inbox of a helpdesk tool (ticket list with requester names and emails, plus an open ticket conversation)"),
 ("h02","en","agile sprint board with cards, assignee avatars and names, ticket keys, due dates"),
 ("h03","en","web mail client: folder list, message list with senders and subjects, reading pane showing an email with signature (phone, address)"),
 ("h04","en","corporate team chat app: channel list, direct messages list, a conversation where someone pastes a database connection string and an API key"),
 ("h05","en","online payments dashboard: recent payments table with customer names, emails, card brand and last 4 digits, amounts, payment IDs"),
 ("h06","en","dark terminal window: kubectl and docker commands, environment variables with tokens, a server prompt user@host, IP addresses"),
 ("h07","en","HR payroll table: employee names, employee IDs, departments, salaries, bank account numbers, tax IDs"),
 ("h08","ja","病院の予約・患者管理画面（患者一覧：氏名、カルテ番号、生年月日、電話番号、保険証番号、予約日時、担当医）"),
 ("h09","ja","不動産会社の顧客管理画面（問い合わせ一覧と顧客詳細：氏名、住所、メール、電話、希望物件、年収、勤務先）"),
 ("h10","ja","社内チャットツール（日本語）で、開発者が本番サーバーの接続情報とAPIキーを誤って貼り付けている会話画面"),
 ("h11","ja","会計ソフトの請求書一覧（取引先の会社名、請求番号、金額、入金予定日、振込先口座、担当者）"),
 ("h12","ja","学校の校務システム：生徒名簿（生徒氏名、学籍番号、保護者氏名、保護者の電話、住所、アレルギー情報）"),
 ("h13","ja","コードエディタで config.yaml を開き、下のターミナルでデプロイを実行している画面（DBパスワード、APIトークン、内部ホスト名、IP）"),
 ("h14","ja","宅配便の配送管理画面（ドライバー名、伝票番号、お届け先の氏名・住所・電話番号、配達予定時間帯）"),
 ("h15","fr","logiciel CRM en français : liste de contacts (nom, entreprise, e-mail, téléphone, ville) et fiche d'un contact avec historique des échanges"),
]
key = os.environ['OPENROUTER_API_KEY']
schema = {"type":"object","additionalProperties":False,"required":["html"],"properties":{"html":{"type":"string"}}}
for sid, lang, desc in specs:
    out = f'{W}/html/{sid}.html'
    if os.path.exists(out): continue
    prompt = (f"Write the HTML body of a realistic screenshot-like page: {desc}. Language of the UI: {lang}. "
      "Size: exactly 1440x900 CSS pixels, fill the whole area like a real desktop app or web app, dense with content. "
      "All data must be fictitious: invent names, companies, addresses; use example.com / example.jp / example.org e-mail domains, "
      "phone numbers containing 0000 or 555-01xx, IP addresses from 192.0.2.0/24, 198.51.100.0/24 or 10.x, and keys/tokens that are random strings you invent "
      "(never real-looking keys of real services with valid checksums). Include ordinary UI chrome too: navigation, buttons, icons as inline SVG, headings, labels, status badges. "
      "Use only inline <style> and inline SVG; no scripts, no external images, no web fonts (the page already loads Noto Sans JP; use font-family 'Noto Sans JP', sans-serif, or monospace for code). "
      "Return JSON {\"html\": \"...\"} where html is everything that goes inside <body>, including a <style> element.")
    body = {"model":"google/gemini-4-hydrogen","messages":[{"role":"user","content":prompt}],
            "reasoning":{"effort":"low","exclude":True},"max_tokens":30000,
            "response_format":{"type":"json_schema","json_schema":{"name":"page","strict":True,"schema":schema}}}
    req = urllib.request.Request('https://openrouter.ai/api/v1/chat/completions', data=json.dumps(body).encode(),
        headers={'Authorization':'Bearer '+key,'Content-Type':'application/json','X-Title':'veilmask eval held-out screens'})
    t = time.time()
    try:
        resp = json.load(urllib.request.urlopen(req, timeout=600))
        html = json.loads(resp['choices'][0]['message']['content'])['html']
    except Exception as e:
        print(sid, 'ERR', e, flush=True); continue
    fonts = '<link href="https://fonts.googleapis.com/css2?family=Noto+Sans+JP:wght@400;500;700&display=block" rel="stylesheet">'
    doc = f'<!DOCTYPE html><html><head><meta charset="utf-8">{fonts}<style>html,body{{margin:0;width:1440px;height:900px;overflow:hidden;font-family:"Noto Sans JP",sans-serif}}</style></head><body>{html}</body></html>'
    open(out, 'w', encoding='utf-8').write(doc)
    print(sid, 'ok', len(html), 'chars', resp.get('usage',{}).get('cost'), 'USD', round(time.time()-t), 's', flush=True)
