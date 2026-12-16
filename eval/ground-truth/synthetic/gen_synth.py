import sys, os, json
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import synth_screens2  # noqa: F401  (registers the second batch)
from synth_screens import SCREENS
out = sys.argv[1]; os.makedirs(out, exist_ok=True); sizes = []
for i, (name, w, h, html) in enumerate(SCREENS, 1):
    f = 'j%02d-%s.html' % (i, name); open(os.path.join(out, f), 'w', encoding='utf-8').write(html); sizes.append([f, w, h])
json.dump(sizes, open(os.path.join(out, 'sizes.json'), 'w'))
print(len(sizes))
