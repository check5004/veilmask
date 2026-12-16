"""Build the review site data and the repository ground truth.
usage: build.py <gtdir> <repo_out_dir> [reviews.json]
- <gtdir>/final.tsv: cid, commons file name, local image path, tag
- <gtdir>/results/<cid>.json: Gemini output
- reviews.json (optional): {id: {status, edits:{rid:{...}}, added:[...], note}} from the review site"""
import sys, os, json, re, shutil, urllib.parse, datetime
from PIL import Image

def flat(im):
    """RGB on white: some Commons screenshots have transparent backgrounds."""
    if im.mode in ('RGBA', 'LA', 'P'):
        im = im.convert('RGBA'); bg = Image.new('RGBA', im.size, (255, 255, 255, 255)); bg.alpha_composite(im); return bg.convert('RGB')
    return im.convert('RGB')
G, OUT = sys.argv[1], sys.argv[2]
REV = json.load(open(sys.argv[3], encoding='utf-8')) if len(sys.argv) > 3 else {}
meta = json.load(open(os.path.join(G, 'meta.json'), encoding='utf-8'))
# 2026-12-16: the reviewer skimmed the set and accepted the model output as ground truth.
# Images without an individual review are therefore 'accepted' rather than 'todo'.
DEFAULT_STATUS = os.environ.get('VM_DEFAULT_STATUS', 'accepted')
CLASSES = ['secret', 'personal', 'system', 'infra', 'context']

def clean(s):
    s = re.sub(r'\[\[(?:[^|\]]*\|)?([^\]]*)\]\]', r'\1', s)
    s = re.sub(r'\[https?://\S+ ([^\]]+)\]', r'\1', s)
    s = re.sub(r"\{\{\s*(?:w|u|user|creator:[^|}]*)\|([^}|]*)(?:\|[^}]*)?\}\}", r'\1', s, flags=re.I)
    s = re.sub(r'\{\{[^{}]*\}\}', '', s); s = re.sub(r"'''?|<[^>]+>", '', s)
    return re.sub(r'\s+', ' ', s).strip(' :;,')

def license_of(t):
    out = []
    for x in re.findall(r'\{\{\s*((?:self\|)?(?:cc|GPL|LGPL|MPL|PD|Apache|BSD|MIT|free screenshot|AGPL|GFDL|Wikimedia-screenshot)[^}]{0,80})', t, re.I):
        x = re.sub(r'^(self\||free screenshot\s*\|\s*license=)', '', x.replace('\n', ' '), flags=re.I)
        for p in x.split('|'):
            p = p.strip().strip('{} ')
            if p and not re.match(r'(migration|attribution|author|BSDu)\b', p, re.I) and '=' not in p and p.lower() != 'self':
                out.append(p)
    return ', '.join(dict.fromkeys(out)) or 'see source page'

def author_of(t):
    m = re.search(r'\|\s*Author\s*=(.*?)(?:\n\s*\||\n\}\})', t, re.S | re.I)
    return (clean(m.group(1))[:200] or 'see source page') if m else 'see source page'

def nbox(b):  # Gemini [ymin,xmin,ymax,xmax] -> [x0,y0,x1,y1], 0-1000
    y0, x0, y1, x1 = [max(0.0, min(1000.0, float(v))) for v in b]
    return [min(x0, x1), min(y0, y1), max(x0, x1), max(y0, y1)]

def px(b, w, h):
    x0, y0, x1, y1 = b
    return [round(x0 * w / 1000), round(y0 * h / 1000), round((x1 - x0) * w / 1000), round((y1 - y0) * h / 1000)]

site_dir = os.path.join(G, 'site')
for d in ('images', 'thumbs'):
    os.makedirs(os.path.join(site_dir, d), exist_ok=True)
for d in ('images', 'gemini-raw'):
    os.makedirs(os.path.join(OUT, d), exist_ok=True)
site, images, sources = [], [], []
rows = [l.rstrip('\n').split('\t') for l in open(os.path.join(G, 'final.tsv'), encoding='utf-8') if l.strip()]
k = 0
for cid, name, path, _tag in rows:
    res = os.path.join(G, 'results', cid + '.json')
    if not os.path.exists(res):
        print('skip', cid, name); continue
    k += 1; iid = '%02d' % k
    src = os.path.join(G, path)
    im = Image.open(src); fmt = (im.format or 'PNG').lower(); alpha = im.mode in ('RGBA', 'LA', 'P'); im = flat(im); w, h = im.size
    ext = 'jpg' if fmt in ('jpeg', 'jpg') else 'png'
    if ext == 'png' and (fmt != 'png' or alpha): im.save(os.path.join(OUT, 'images', iid + '.png'))
    else: shutil.copyfile(src, os.path.join(OUT, 'images', iid + '.' + ext))
    im.save(os.path.join(site_dir, 'images', iid + '.webp'), 'WEBP', quality=92)
    t = im.copy(); t.thumbnail((300, 300)); t.save(os.path.join(site_dir, 'thumbs', iid + '.webp'), 'WEBP', quality=80)
    r = json.load(open(res, encoding='utf-8'))
    shutil.copyfile(res, os.path.join(OUT, 'gemini-raw', iid + '.json'))
    regs = []
    for i, x in enumerate(r.get('regions', [])):
        if isinstance(x.get('box_2d'), list) and len(x['box_2d']) == 4:
            regs.append({'rid': 'g%d' % i, 'box': nbox(x['box_2d']), 'text': x.get('text', ''), 'class': x.get('class', 'context'),
                         'kind': x.get('kind', 'other'), 'confidence': x.get('confidence', ''), 'note_ja': x.get('note_ja', '')})
    tricky = [{'box': nbox(x['box_2d']), 'what': x.get('what', '')} for x in r.get('tricky_non_sensitive', [])
              if isinstance(x.get('box_2d'), list) and len(x['box_2d']) == 4]
    tx = meta.get(name, '')
    if name.startswith('synthetic:'):
        stem = name.split(':', 1)[1]
        src_info = {'title': stem, 'url': 'https://github.com/check5004/veilmask/tree/main/eval/ground-truth/synthetic',
                    'author': 'veilmask contributors (generated, all data fictitious)', 'license': 'MIT OR Apache-2.0',
                    'resolution_note': 'synthetic (rendered HTML)'}
    else:
      src_info = {'title': 'File:' + name, 'url': 'https://commons.wikimedia.org/wiki/File:' + urllib.parse.quote(name.replace(' ', '_')),
                'author': author_of(tx), 'license': license_of(tx),
                'resolution_note': 'original' if path.startswith('orig/') else 'Wikimedia 960px-wide thumbnail'}
    synthetic = name.startswith('synthetic:')
    site.append({'id': iid, 'file': 'images/%s.webp' % iid, 'thumb': 'thumbs/%s.webp' % iid, 'w': w, 'h': h, 'title': name,
                 'source_page': src_info['url'], 'synthetic': name.startswith('synthetic:'), 'license': src_info['license'], 'author': src_info['author'],
                 'screen_type': r.get('screen_type', ''), 'language': r.get('language', ''), 'summary_ja': r.get('summary_ja', ''),
                 'regions': regs, 'tricky': tricky})
    rv = REV.get(iid, {}); edits = rv.get('edits', {})
    out_regs, removed = [], []
    for g in regs:
        e = edits.get(g['rid'], {}); m = {**g, **{kk: vv for kk, vv in e.items() if kk != 'deleted'}}
        item = {'id': g['rid'], 'class': m['class'], 'kind': m['kind'], 'text': m['text'], 'bbox': px(m['box'], w, h),
                'box_norm': [round(v, 1) for v in m['box']], 'origin': 'gemini', 'confidence': g['confidence'],
                'human_edited': bool(e), 'note_ja': g['note_ja']}
        (removed if e.get('deleted') else out_regs).append(item)
    for a in rv.get('added', []):
        out_regs.append({'id': a['rid'], 'class': a.get('class', 'personal'), 'kind': a.get('kind', 'other'), 'text': a.get('text', ''),
                         'bbox': px(a['box'], w, h), 'box_norm': [round(v, 1) for v in a['box']], 'origin': 'human',
                         'confidence': 'high', 'human_edited': True, 'note_ja': ''})
    images.append({'id': iid, 'synthetic': name.startswith('synthetic:'), 'file': 'images/%s.%s' % (iid, ext), 'width': w, 'height': h, 'source': src_info,
                   'screen_type': r.get('screen_type', ''), 'language': r.get('language', ''), 'summary_ja': r.get('summary_ja', ''),
                   'review': {'status': rv.get('status') or DEFAULT_STATUS, 'note': rv.get('note', ''), 'updated_at': rv.get('updatedAt')},
                   'regions': out_regs, 'removed_by_reviewer': removed,
                   'non_sensitive': [{'bbox': px(x['box'], w, h), 'what': x['what']} for x in tricky]})
    sources.append((iid, src_info))
json.dump(site, open(os.path.join(site_dir, 'gemini.json'), 'w', encoding='utf-8'), ensure_ascii=False)
gt = {'format': 'veilmask-ground-truth/1', 'generated': datetime.date.today().isoformat(),
      'annotator': {'model': 'google/gemini-4-hydrogen (OpenRouter)', 'prompt': 'prompt.md', 'human_review': 'accepted: model output accepted by the reviewer after a skim (2026-12-16); ok/fixed: reviewed one by one in the review page'},
      'bbox': '[x, y, width, height] in pixels of the image file; box_norm is [x0, y0, x1, y1] on a 0-1000 scale',
      'classes': CLASSES, 'images': images}
json.dump(gt, open(os.path.join(OUT, 'annotations.json'), 'w', encoding='utf-8'), ensure_ascii=False, indent=1)
with open(os.path.join(OUT, 'SOURCES.md'), 'w', encoding='utf-8') as f:
    f.write('# Image sources\n\nImages marked synthetic were rendered from `synthetic/` (HTML with fictitious Japanese business data, MIT OR Apache-2.0). '
            'The others come from Wikimedia Commons under the free licences listed below. '
            'They are redistributed here unchanged except where noted (some are the 960 px wide thumbnails Commons serves). '
            'Reuse them under the same licence terms and credit the authors.\n\n| ID | File | Author | Licence | Resolution |\n|---|---|---|---|---|\n')
    for iid, s in sources:
        a = s['author'].replace('|', '/')
        t = s['title'][5:] if s['title'].startswith('File:') else s['title']
        f.write('| %s | [%s](%s) | %s | %s | %s |\n' % (iid, t, s['url'], a, s['license'], s['resolution_note']))
n = sum(len(i['regions']) for i in images)
print('built', len(images), 'images,', n, 'regions')
