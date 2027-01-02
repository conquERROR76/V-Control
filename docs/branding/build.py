from pathlib import Path
import pymupdf as pdf,io,zipfile
from PIL import Image,ImageDraw,ImageFont
root=Path(__file__).parent
Y='#FFDD00'
W='#F5F6FA'
B='#101014'
def path(d,c=Y):return f'<path fill="{c}" d="{d}"/>'
def line(d,w,c=W):return f'<path fill="none" stroke="{c}" stroke-linejoin="round" stroke-linecap="round" stroke-width="{w}" d="{d}"/>'
def dot(x,y,r,c=Y):return f'<circle cx="{x}" cy="{y}" r="{r}" fill="{c}"/>'
def repeat(s,n):return ''.join(f'<g transform="rotate({360*i/n} 50 50)">{s}</g>' for i in range(n))
marks=[
('Kesit',path('M5 17H29L50 57L71 17H95L57 85H43Z')+path('M40 17H60L50 37Z',W)),
('İbre',line('M19 74A39 39 0 1 1 81 74',12)+path('M29 42L48 57L77 24L57 70Q49 81 41 69Z') ),
('Türbin',repeat(path('M38 42Q22 17 49 6Q69 6 80 19Q54 17 52 36Z'),4)+dot(50,50,9,W)),
('Darbe',line('M9 41H25L41 78L61 20L72 48H91',12,Y)),
('Kanat',path('M4 16L44 31V48L13 36ZM96 16L56 31V48L87 36Z',W)+path('M18 46L50 60L82 46L72 66L50 84L28 66Z')),
('Kontak',line('M26 26A36 36 0 1 0 74 26',13)+line('M34 39L50 63L66 39',12,Y)+line('M50 12V29',10,Y)),
('Devir',path('M72 16A41 41 0 1 0 72 84L62 70A24 24 0 1 1 62 30Z',W)+path('M34 40H50L57 54L77 18H95L64 68H49Z')),
('Akım',path('M6 17H27L46 54L36 74Z',W)+path('M61 12H91L65 41H84L36 92L51 54H38Z')),
('Eğri',line('M10 24L36 70Q47 90 58 69L85 20',13,Y)+dot(74,40,15,B)+dot(74,40,10,W)),
('Petek',path('M50 5L89 27V46L50 24L11 46V27Z',W)+path('M11 54L42 72V43L50 38L58 43V72L89 54V73L50 95L11 73Z')),
('Kademeler',path('M6 19H24L51 69L42 86ZM33 19H51L64 43L55 60Z')+path('M76 19H94L59 86H49L54 76L68 48L64 41Z',W)),
('Yörünge',line('M87 53A37 37 0 1 1 56 13',10)+dot(77,23,9)+line('M31 40L50 68L69 40',11,Y))
]
extra=root/'neon.txt'
if extra.exists():
 for row in extra.read_text('utf-8-sig').splitlines():
  if row.strip():
   name,s=row.split('|')
   marks.append((name,s.replace('#42E8D0',Y).replace('#F5F8FF',W)))
def svg(s):return f'<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 100 100">{s}</svg>'
def render(s):
 with pdf.open(stream=svg(s).encode(),filetype='svg') as doc:
  pix=doc[0].get_pixmap(alpha=True)
  return Image.open(io.BytesIO(pix.tobytes('png'))).convert('RGBA').resize((1024,1024),1)
def font(n,b=False):return ImageFont.truetype('C:/Windows/Fonts/'+('segoeuib' if b else 'segoeui')+'.ttf',n)
page=Image.new('RGB',(2520,1910),'#0A0A0D')
d=ImageDraw.Draw(page)
def label(x,y,s,n,c=W,b=False,anchor='lt'):d.text((x,y),s,c,font(n,b),anchor=anchor)
label(80,64,'V-Control',88,W,True)
label(2440,96,'bykyo.    /    18 AMBLEM',34,Y,True,'rt')
small=Image.new('RGB',(6*100,3*82),B)
html=''
for i,(name,s) in enumerate(marks):
 k=f'{i+1:02}'
 folder=root/'V-Control'/k
 folder.mkdir(parents=True,exist_ok=True)
 logo=render(s)
 tile=render(f'<rect width="100" height="100" rx="22" fill="{B}"/><g transform="translate(6 6) scale(.88)">{s}</g>')
 (folder/f'{k}.svg').write_text(svg(s),'utf8')
 logo.save(folder/f'{k}.png')
 tile.save(folder/f'{k}.ico',sizes=[(a,a) for a in (16,20,24,32,40,48,64,96,128,256)])
 x=80+i%6*396;y=220+i//6*532
 d.rounded_rectangle((x,y,x+378,y+512),28,'#17171D')
 label(x+28,y+29,k,30,Y,True)
 def paste(im,p,a,b,n):
  t=p.resize((n,n),1);im.paste(t,(a,b),t)
 paste(page,logo,x+65,y+89,248)
 label(x+189,y+366,name,36,W,True,'mt')
 for j,n in enumerate((16,24,32)):
  paste(page,tile,x+125+j*52-n//2,y+460-n//2,n)
  paste(small,tile,i%6*100+5+j*28,i//6*82+30,n)
 ImageDraw.Draw(small).text((i%6*100+6,i//6*82+5),k,Y,font(14))
 html+=f'<div>{svg(s)}<span><b>{k}</b> {name}</span></div>'
label(80,1845,'WINDOWS     /     16   ·   24   ·   32 px',25,'#AAAAB6',True)
label(2440,1845,'V-CONTROL     /     01 — 18',25,'#AAAAB6',True,'rt')
page.save(root/'V-Control.png')
page.resize((1008,764),1).save(root/'proof.png')
small.save(root/'tray.png')
(root/'gallery.html').write_text("""<!DOCTYPE html><html lang="tr"><meta charset="utf-8"><title>V-Control</title><style>main{display:grid;grid-template-columns:repeat(6,1fr);gap:6px}div{border-radius:var(--radius,10px);background:#15151b;color:#f5f6fa;text-align:center;padding:16px 0;font:600 12px Segoe UI,sans-serif}svg{width:62%;height:auto;display:block;margin:0 auto 12px}b{color:#ffdd00;margin-right:3px}@media(max-width:610px){main{grid-template-columns:repeat(3,1fr)}}</style><main>"""+html+'</main></html>','utf8')
with zipfile.ZipFile(root/'V-Control.zip','w',zipfile.ZIP_DEFLATED) as z:
 for f in [root/'V-Control.png',root/'gallery.html',root/'tray.png',*sorted((root/'V-Control').glob('*/*'))]:z.write(f,f.relative_to(root))


