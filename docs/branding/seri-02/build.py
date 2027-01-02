from pathlib import Path
source=(Path(__file__).parent.parent/'build.py').read_text('utf-8-sig')
exec(source.split('marks=[')[0])
def rot(s,a):return f'<g transform="rotate({a} 50 50)">{s}</g>'
def scale(s,r,x=50,y=50):return f'<g transform="translate({x-50*r} {y-50*r}) scale({r})">{s}</g>'
def blades(d,n,colors,a=0):return ''.join(rot(path(d,colors[i%len(colors)]),a+i*360/n) for i in range(n))
def box(x,y,w,h,r,c):return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{c}"/>'
def ring(x,y,r,w,c):return f'<circle cx="{x}" cy="{y}" r="{r}" fill="none" stroke="{c}" stroke-width="{w}"/>'
def v(x,y,r,c):return scale(path('M7 16H30L50 56L70 16H93L56 84H44Z',c),r,x,y)
sail='M41 39C25 20 39 3 58 7Q72 10 80 22Q59 20 54 36Z'
blade='M44 37Q33 17 53 6Q69 7 79 18Q57 20 55 37Z'
petal='M40 40C13 22 40 -3 62 10Q71 17 65 26L55 37Z'
fan=blades(sail,3,[W])+dot(50,50,9,Y)
marks=[
('Esinti',blades(petal,3,[Y,W,W],12)+ring(50,50,7,6,Y)),
('Çark',blades(blade,6,[W,Y])+dot(50,50,8)),
('Pala',blades('M39 39L33 17L50 6L77 13L55 35Z',4,[W,Y],-14)+dot(50,50,10,W)),
('Sarmal',blades('M39 44Q22 4 61 6Q83 9 92 36Q69 13 54 38Z',3,[Y])+dot(50,50,8,W)),
('Rüzgâr',ring(50,50,41,7,W)+scale(blades(sail,3,[Y])+dot(50,50,9,W),.76)),
('Jet',blades('M43 37Q32 15 57 5L71 10Q53 16 52 35Z',8,[Y])+ring(50,50,8,6,W)),
('Makas',path('M5 17H31L47 49L35 72Z',W)+path('M69 17H95L57 85H35Z')),
('Çift V',path('M5 17H23L50 62L77 17H95L55 84H45Z')+path('M33 17H67L50 46Z',W)),
('Kavis',path('M6 17H29L47 57Q50 64 53 57L71 17H94L66 75Q50 98 34 75Z')+dot(50,26,9,W)),
('Yelken',path('M6 16Q35 17 44 48L50 75Z',W)+path('M50 87Q44 30 94 13Q62 49 50 87Z')),
('Basamak',path('M4 17H27L50 58L61 38H84L57 84H43Z')+path('M72 17H95L87 31H64Z',W)),
('Kırılım',path('M6 16L32 23L50 58L68 23L94 16L50 89Z')+path('M38 12L50 16L62 12L50 39Z',W)),
('Sürgü',box(5,23,90,54,27,Y)+dot(67,50,21,B)+v(67,51,.35,W)),
('Dikey',box(23,5,54,90,27,W)+dot(50,33,21,B)+v(50,34,.35,Y)+box(45,61,10,20,5,B)),
('Röle',line('M41 29H30A21 21 0 0 0 30 71H41',9)+dot(68,50,25)+v(68,51,.39,B)),
('Kilit',box(5,23,90,54,14,W)+box(11,29,78,42,9,B)+box(51,32,35,36,7,Y)+v(31,51,.33,W)+box(65,40,7,20,3,B)),
('Eksen',rot(box(5,25,90,50,25,W)+dot(69,50,20,B)+dot(69,50,13)+box(19,46,19,8,4,B),-45)),
('Geçiş',path('M6 26H56L30 74H6Z',W)+path('M65 26H94V74H39Z')+box(71,38,8,24,4,B)),
('Rotor V',blades('M43 27Q39 11 53 5Q68 6 77 15Q58 15 55 27Z',6,[W])+v(50,51,.39,Y)),
('Üç V',repeat(path('M20 18L35 11L50 25L65 11L80 18L50 40Z'),3)+dot(50,50,6,W)),
('Pervaz',path('M3 22H19L50 70L81 22H97L56 89H44Z')+scale(fan,.43,50,27)),
('Uçuş',path('M53 69Q57 29 95 21Q91 48 53 69Z')+path('M47 69Q9 48 5 21Q43 29 47 69Z',W)+dot(50,42,8)+path('M39 71Q50 77 61 71L50 93Z')),
('Göbek',blades('M31 36Q18 12 49 6Q70 5 82 20Q58 15 53 27Z',4,[Y])+v(50,51,.38,W)),
('Dönüş',blades('M40 32Q20 6 56 5Q76 6 87 24Q65 14 55 30Z',3,[W])+v(50,51,.40,Y))
]
def svg(s):return f'<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 100 100">{s}</svg>'
def render(s):
 with pdf.open(stream=svg(s).encode(),filetype='svg') as doc:
  pix=doc[0].get_pixmap(alpha=True)
  return Image.open(io.BytesIO(pix.tobytes('png'))).convert('RGBA').resize((1024,1024),1)
def font(n,b=False):return ImageFont.truetype('C:/Windows/Fonts/'+('segoeuib' if b else 'segoeui')+'.ttf',n)
page=Image.new('RGB',(2520,2650),'#0A0A0D')
d=ImageDraw.Draw(page)
def label(x,y,s,n,c=W,b=False,anchor='lt'):d.text((x,y),s,c,font(n,b),anchor=anchor)
label(80,64,'V-Control',88,W,True)
label(2440,96,'bykyo.    /    24 AMBLEM     /     02',34,Y,True,'rt')
small=Image.new('RGB',(6*100,4*82),B)
html=''
for i,(name,s) in enumerate(marks):
 if i%6==0:
  group=['Pervane','V harfi','Açma-kapama anahtarı','Pervane + V'][i//6]
  label(82,216+i//6*582,group,34,W,True)
  html+=f'<strong>{group}</strong>'
 k=f'{i+19:02}'
 folder=root/'V-Control'/k
 folder.mkdir(parents=True,exist_ok=True)
 logo=render(s)
 tile=render(f'<rect width="100" height="100" rx="22" fill="{B}"/><g transform="translate(6 6) scale(.88)">{s}</g>')
 (folder/f'{k}.svg').write_text(svg(s),'utf8')
 logo.save(folder/f'{k}.png')
 tile.save(folder/f'{k}.ico',sizes=[(a,a) for a in (16,20,24,32,40,48,64,96,128,256)])
 x=80+i%6*396;y=270+i//6*582
 d.rounded_rectangle((x,y,x+378,y+495),28,'#17171D')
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
label(80,2580,'WINDOWS     /     16   ·   24   ·   32 px',25,'#AAAAB6',True)
label(2440,2580,'V-CONTROL     /     19 — 42',25,'#AAAAB6',True,'rt')
page.save(root/'V-Control-02.png')
page.resize((1008,1060),1).save(root/'proof.png')
small.save(root/'tray.png')
(root/'gallery.html').write_text("""<!DOCTYPE html><html lang="tr"><meta charset="utf-8"><title>V-Control</title><style>main{display:grid;grid-template-columns:repeat(6,1fr);gap:6px}strong{grid-column:1/-1;font:600 15px Segoe UI,sans-serif;margin:8px 0 3px}div{border-radius:var(--radius,10px);background:#15151b;color:#f5f6fa;text-align:center;padding:16px 0;font:600 12px Segoe UI,sans-serif}svg{width:62%;height:auto;display:block;margin:0 auto 12px}b{color:#ffdd00;margin-right:3px}@media(max-width:610px){main{grid-template-columns:repeat(3,1fr)}}</style><main>"""+html+'</main></html>','utf8')
with zipfile.ZipFile(root/'V-Control-02.zip','w',zipfile.ZIP_DEFLATED) as z:
 for f in [root/'V-Control-02.png',root/'gallery.html',root/'tray.png',*sorted((root/'V-Control').glob('*/*'))]:z.write(f,f.relative_to(root))




