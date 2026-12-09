"""Send each image to google/gemini-4-hydrogen on OpenRouter, one at a time, and save the JSON.
usage: annotate.py <gtdir> [ids...]"""
import sys, os, json, base64, time, urllib.request, mimetypes, io
from PIL import Image

def flat(im):
    """RGB on white: some Commons screenshots have transparent backgrounds."""
    if im.mode in ('RGBA', 'LA', 'P'):
        im = im.convert('RGBA'); bg = Image.new('RGBA', im.size, (255, 255, 255, 255)); bg.alpha_composite(im); return bg.convert('RGB')
    return im.convert('RGB')
G=sys.argv[1]; only=set(sys.argv[2:])
system=open(os.path.join(G,'prompt_system.md'),encoding='utf-8').read()
box={"type":"array","items":{"type":"integer"},"minItems":4,"maxItems":4}
schema={"type":"object","additionalProperties":False,"required":["screen_type","language","summary_ja","regions","tricky_non_sensitive"],"properties":{
 "screen_type":{"type":"string"},"language":{"type":"string"},"summary_ja":{"type":"string"},
 "regions":{"type":"array","items":{"type":"object","additionalProperties":False,"required":["box_2d","text","class","kind","confidence","note_ja"],"properties":{
   "box_2d":box,"text":{"type":"string"},"class":{"type":"string","enum":["secret","personal","system","infra","context"]},
   "kind":{"type":"string"},"confidence":{"type":"string","enum":["high","medium","low"]},"note_ja":{"type":"string"}}}},
 "tricky_non_sensitive":{"type":"array","items":{"type":"object","additionalProperties":False,"required":["box_2d","what"],"properties":{"box_2d":box,"what":{"type":"string"}}}}}}
os.makedirs(os.path.join(G,'results'),exist_ok=True)
key=os.environ['OPENROUTER_API_KEY']
for line in open(os.path.join(G,'final.tsv'),encoding='utf-8'):
    cid,name,path,_=line.rstrip('\n').split('\t')
    if only and cid not in only: continue
    out=os.path.join(G,'results',cid+'.json')
    if os.path.exists(out): continue
    im=flat(Image.open(os.path.join(G,path))); buf=io.BytesIO(); im.save(buf,'PNG')
    url='data:image/png;base64,'+base64.b64encode(buf.getvalue()).decode()
    body={"model":"google/gemini-4-hydrogen","messages":[{"role":"system","content":system},{"role":"user","content":[
        {"type":"text","text":("Annotate this screenshot (%dx%d px). Output box_2d normalised to 0-1000."%im.size)+(" This image is synthetic: every name, address, key and token in it is fictitious and was created to test a redaction tool." if name.startswith("synthetic:") else "")+(" For class secret, do not copy the value: write only its first 6 characters followed by an ellipsis in the text field." if os.environ.get("VM_SHORT_SECRETS") else "")},{"type":"image_url","image_url":{"url":url}}]}],
        "reasoning":{"effort":"high","exclude":True},"max_tokens":40000,
        "response_format":{"type":"json_schema","json_schema":{"name":"mask_annotations","strict":True,"schema":schema}}}
    req=urllib.request.Request('https://openrouter.ai/api/v1/chat/completions',data=json.dumps(body).encode(),
        headers={'Authorization':'Bearer '+key,'Content-Type':'application/json','X-Title':'veilmask eval ground truth'})
    t=time.time()
    try:
        resp=json.load(urllib.request.urlopen(req,timeout=600))
    except Exception as e:
        print(cid,'ERR',e,flush=True); continue
    msg=resp['choices'][0]['message'].get('content') or ''
    u=resp.get('usage',{})
    try:
        data=json.loads(msg)
    except Exception:
        open(os.path.join(G,'results',cid+'.bad.txt'),'w').write(msg); print(cid,'BAD JSON',resp['choices'][0].get('finish_reason'),resp['choices'][0].get('native_finish_reason'),u.get('completion_tokens'),flush=True); continue
    data['_meta']={'model':resp.get('model'),'generation_id':resp.get('id'),'usage':u,'seconds':round(time.time()-t,1),'input_size':list(im.size)}
    json.dump(data,open(out,'w',encoding='utf-8'),ensure_ascii=False,indent=1)
    print(cid,'ok',len(data.get('regions',[])),'regions',u.get('cost'),'USD',round(time.time()-t),'s',flush=True)
