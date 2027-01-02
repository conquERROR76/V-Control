from pathlib import Path
base=(Path(__file__).parent.parent/'seri-02/build.py').read_text('utf-8-sig')
exec(base.rsplit('marks=[',1)[0])
def victus(w,c):
 return scale(path('M0 25H33L50 42L67 25H100L50 75Z',c),w/100,50,52)
orig='M43 27Q39 11 53 5Q68 6 77 15Q58 15 55 27Z'
wide='M40 25Q37 9 51 4Q68 4 81 17Q59 13 56 25Z'
thin='M45 23Q46 7 60 5Q74 8 83 19Q65 11 54 24Z'
swept='M40 25C38 8 50 3 62 6Q75 9 84 21Q67 12 55 25Z'
flat='M39 26L45 9L60 5L79 15L61 16L54 26Z'
marks=[
('Klasik',blades(orig,6,[W])+victus(35,Y)),
('Geniş',blades(wide,6,[W],-9)+victus(43,Y)),
('İnce',blades(thin,6,[W],-12)+victus(46,Y)),
('Çelik',blades(flat,6,[W],-5)+victus(41,Y)),
('Akış',blades(swept,6,[Y],-10)+victus(43,W)),
('Çift ton',blades(orig,6,[W,W,Y],-6)+victus(36,Y)),
('Halka',blades(thin,6,[W],-10)+ring(50,50,22,3,Y)+victus(33,W)),
('Tek renk',blades(wide,6,[Y],-9)+victus(43,Y))
]
def svg(s):return f'<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 100 100">{s}</svg>'
def render(s):
 with pdf.open(stream=svg(s).encode(),filetype='svg') as doc:
  pix=doc[0].get_pixmap(alpha=True)
  return Image.open(io.BytesIO(pix.tobytes('png'))).convert('RGBA').resize((1024,1024),1)
def font(n,b=False):return ImageFont.truetype('C:/Windows/Fonts/'+('segoeuib' if b else 'segoeui')+'.ttf',n)
page=Image.new('RGB',(1730,1360),'#0A0A0D')
d=ImageDraw.Draw(page)
def label(x,y,s,n,c=W,b=False,anchor='lt'):d.text((x,y),s,c,font(n,b),anchor=anchor)
label(80,64,'V-Control',88,W,True)
label(1650,96,'bykyo.    /    ROTOR V     /     37',34,Y,True,'rt')
small=Image.new('RGB',(4*100,2*82),B)
html=''
for i,(name,s) in enumerate(marks):
 k='37'+chr(65+i)
 folder=root/'V-Control'/k
 folder.mkdir(parents=True,exist_ok=True)
 logo=render(s)
 tile=render(f'<rect width="100" height="100" rx="22" fill="{B}"/><g transform="translate(6 6) scale(.88)">{s}</g>')
 (folder/f'{k}.svg').write_text(svg(s),'utf8')
 logo.save(folder/f'{k}.png')
 tile.save(folder/f'{k}.ico',sizes=[(a,a) for a in (16,20,24,32,40,48,64,96,128,256)])
 x=80+i%4*396;y=205+i//4*530
 d.rounded_rectangle((x,y,x+378,y+495),28,'#17171D')
 label(x+28,y+29,k,30,Y,True)
 def paste(im,p,a,b,n):
  t=p.resize((n,n),1);im.paste(t,(a,b),t)
 paste(page,logo,x+54,y+68,270)
 label(x+189,y+366,name,36,W,True,'mt')
 for j,n in enumerate((16,24,32)):
  paste(page,tile,x+125+j*52-n//2,y+460-n//2,n)
  paste(small,tile,i%4*100+5+j*28,i//4*82+30,n)
 ImageDraw.Draw(small).text((i%4*100+6,i//4*82+5),k,Y,font(14))
 html+=f'<div>{svg(s)}<span><b>{k}</b> {name}</span></div>'
label(80,1290,'WINDOWS     /     16   ·   24   ·   32 px',25,'#AAAAB6',True)
label(1650,1290,'V-CONTROL     /     37A   /   37H',25,'#AAAAB6',True,'rt')
page.save(root/'Rotor-37.png')
page.resize((865,680),1).save(root/'proof.png')
small.save(root/'tray.png')
(root/'gallery.html').write_text("""<!DOCTYPE html><html lang="tr"><meta charset="utf-8"><title>V-Control</title><style>main{display:grid;grid-template-columns:repeat(4,1fr);gap:6px}strong{grid-column:1/-1;font:600 15px Segoe UI,sans-serif;margin:8px 0 3px}div{border-radius:var(--radius,10px);background:#15151b;color:#f5f6fa;text-align:center;padding:16px 0;font:600 12px Segoe UI,sans-serif}svg{width:62%;height:auto;display:block;margin:0 auto 12px}b{color:#ffdd00;margin-right:3px}@media(max-width:610px){main{grid-template-columns:repeat(2,1fr)}}</style><main>"""+html+'</main></html>','utf8')
with zipfile.ZipFile(root/'Rotor-37.zip','w',zipfile.ZIP_DEFLATED) as z:
 for f in [root/'Rotor-37.png',root/'gallery.html',root/'tray.png',*sorted((root/'V-Control').glob('*/*'))]:z.write(f,f.relative_to(root))







