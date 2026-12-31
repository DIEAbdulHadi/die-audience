"""Makes the film of docs/how-it-works.md (key.mp4) and draws its two pictures.

    python docs/key.py                  # writes key.mp4 and docs/wave.svg
    audience key.mp4 --all
    python docs/key.py key-seen         # also draws docs/clock.svg from what was noticed
"""
import json, os, struct, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
# A key (a small grey square) falls onto a table and rings: two tones and a short burst of noise.
RING = ("if(gt(t\\,1)\\,0.55*sin(2*PI*1760*(t-1))*exp(-7*(t-1))+0.2*sin(2*PI*4310*(t-1))*exp(-18*(t-1))"
        "+0.4*(random(0)*2-1)*exp(-140*(t-1))\\,0)")
lavfi = lambda source: ['-f', 'lavfi', '-i', source]
subprocess.run(['ffmpeg', '-v', 'error', '-y',
    *lavfi('color=c=0x303040:s=640x360:d=3:r=30'), *lavfi('color=c=0xd8d8d8:s=48x48:d=3:r=30'),
    *lavfi('color=c=0x8a5a30:s=640x40:d=3:r=30'), *lavfi(f'aevalsrc={RING}:s=48000:d=3'),
    '-filter_complex', "[0][2]overlay=0:300[t];[t][1]overlay=x=296:y='if(lt(t\\,1)\\,252*t*t\\,252)'[v]",
    '-map', '[v]', '-map', '3:a', '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-b:a', '192k', '-t', '3', 'key.mp4'], check=True)

def card(name, height, title, parts):
    text = lambda x, y, s: f'<text x="{x}" y="{y}" fill="#ece6f5">{s}</text>'
    with open(os.path.join(HERE, name), 'w', encoding='utf-8', newline='\n') as f:
        f.write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 720 {height}" width="720" height="{height}" '
                f'font-family="system-ui, sans-serif" font-size="14">\n<title>{title}</title>\n'
                f'<rect width="720" height="{height}" rx="12" fill="#1a1426"/>\n'
                + '\n'.join(text(*p[1:]) if p[0] == 'text' else p[1] for p in parts) + '\n</svg>\n')

# Five thousandths of a second of the ringing, as the tool gets it: 22050 samples a second.
raw = subprocess.run(['ffmpeg', '-v', 'error', '-i', 'key.mp4', '-ac', '1', '-ar', '22050', '-f', 'f32le', '-'], capture_output=True, check=True).stdout
start = int(1.02 * 22050)
wave = struct.unpack('<%df' % 111, raw[start * 4:(start + 111) * 4])
top = max(map(abs, wave))
at = [(40 + i * 640 / 110, 110 - v / top * 60) for i, v in enumerate(wave)]
step = 22050 / 1760 * 640 / 110
card('wave.svg', 220, 'The ringing of the key, five thousandths of a second', [
    ('text', 40, 30, 'The ringing key, 5 thousandths of a second. Each dot is one sample.'),
    ('raw', '<path d="M' + ' L'.join(f'{x:.1f} {y:.1f}' for x, y in at) + '" fill="none" stroke="#b487f5" stroke-width="2"/>'),
    ('raw', ''.join(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="2.5" fill="#f29ad8"/>' for x, y in at)),
    ('raw', f'<path d="M40 180 v10 h{step:.1f} v-10" fill="none" stroke="#ece6f5" stroke-width="1.5"/>'),
    ('text', 48 + step, 192, 'one round of the 1760 Hz tone: about 12.5 samples'),
])

if len(sys.argv) > 1:
    events = json.load(open(os.path.join(sys.argv[1], 'timeline.json'), encoding='utf-8'))
    x = lambda t: 110 + t * 290
    parts = [('text', 30, 30, 'One clock for both (the first 2 seconds)'), ('text', 30, 80, 'see'), ('text', 30, 140, 'hear')]
    for e in events:
        label = {'move': 'something falls', 'hold': 'nothing moves', 'silence': 'silence', 'hit': 'hit', 'melody': 'held note'}.get(e['kind'])
        if not label or e['start'] > 1.5:
            continue
        row, colour = (65, '#8d5ee8') if e['sense'] == 'eyes' else (125, '#d9539f')
        width = max((min(e['end'], 2) - e['start']) * 290, 4)
        parts.append(('raw', f'<rect x="{x(e["start"]):.1f}" y="{row}" width="{width:.1f}" height="22" rx="4" fill="{colour}"/>'))
        parts.append(('text', x(e['start']) + 6, row + 40 if e['kind'] == 'hit' else row - 6, label))
    for t in (0, 0.5, 1, 1.5, 2):
        parts.append(('text', x(t) - 10, 200, f'{t:g} s'))
    parts.append(('raw', f'<path d="M{x(1)} 50 V180" stroke="#ece6f5" stroke-dasharray="4 4"/>'))
    card('clock.svg', 215, 'What the eyes and the ears noticed, on one line of time', parts)
