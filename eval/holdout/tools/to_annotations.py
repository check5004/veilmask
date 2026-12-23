"""Turn Gemini results (<workdir>/results/hNN.json) into annotations.json.
usage: python3 to_annotations.py <workdir>"""
import json, glob, os, shutil, sys
from PIL import Image
W = sys.argv[1] if len(sys.argv) > 1 else "work"
os.makedirs(f"{W}/gt/images", exist_ok=True)
imgs = []
for f in sorted(glob.glob(f'{W}/results/h*.json')):
    cid = os.path.basename(f)[:-5]
    d = json.load(open(f, encoding='utf-8'))
    src = f'{W}/html/{cid}.png'
    shutil.copy(src, f'{W}/gt/images/{cid}.png')
    W, H = Image.open(src).size
    def px(b):
        y0, x0, y1, x1 = b
        x, y = round(x0 * W / 1000), round(y0 * H / 1000)
        return [x, y, max(1, round(x1 * W / 1000) - x), max(1, round(y1 * H / 1000) - y)]
    regs = [{'id': f'g{i}', 'class': r['class'], 'kind': r['kind'], 'text': r['text'], 'bbox': px(r['box_2d'])}
            for i, r in enumerate(d['regions'])]
    ns = [{'bbox': px(t['box_2d']), 'what': t['what']} for t in d.get('tricky_non_sensitive', [])]
    lang = d.get('language', '?')[:2].lower()
    imgs.append({'id': cid, 'file': f'images/{cid}.png', 'width': W, 'height': H, 'language': lang,
                 'screen_type': d.get('screen_type'), 'regions': regs, 'non_sensitive': ns})
json.dump({'format': 'veilmask-ground-truth/1', 'images': imgs}, open(f'{W}/gt/annotations.json', 'w'), ensure_ascii=False, indent=1)
print(len(imgs), sum(len(i['regions']) for i in imgs))
