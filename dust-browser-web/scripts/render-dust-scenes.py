"""Rasterize Dust's original procedural homepage shaders for a no-WebGL site preview.
Requires Mesa EGL/GLES and ImageMagick. Outputs are static WebP posters; no AI assets.
"""
import ctypes as c
import json
import os
from pathlib import Path
import subprocess

root = Path(__file__).resolve().parents[1]
os.environ.setdefault("EGL_PLATFORM", "surfaceless")
os.environ.setdefault("LIBGL_ALWAYS_SOFTWARE", "1")

EGL = c.CDLL("libEGL.so.1")
GL = c.CDLL("libGLESv2.so.2")
I, U, P, F, B = c.c_int, c.c_uint, c.c_void_p, c.c_float, c.c_char_p
def fn(lib, name, restype, *args):
    f = getattr(lib, name)
    f.restype, f.argtypes = restype, args
    return f
get_display = fn(EGL,"eglGetDisplay", P,P)
initialize = fn(EGL,"eglInitialize",U,P,c.POINTER(I),c.POINTER(I))
choose = fn(EGL,"eglChooseConfig",U,P,c.POINTER(I),c.POINTER(P),I,c.POINTER(I))
bind_api = fn(EGL,"eglBindAPI",U,U)
create_surface = fn(EGL,"eglCreatePbufferSurface",P,P,P,c.POINTER(I))
create_context = fn(EGL,"eglCreateContext",P,P,P,P,c.POINTER(I))
make_current = fn(EGL,"eglMakeCurrent",U,P,P,P,P)

width,height=1280,720
display=get_display(None); major=I(); minor=I()
assert initialize(display,c.byref(major),c.byref(minor)), "EGL initialization failed"
assert bind_api(0x30A0)
attributes=(I*13)(0x3033,1,0x3040,4,0x3024,8,0x3023,8,0x3022,8,0x3021,8,0x3038)
config=P(); count=I(); assert choose(display,attributes,c.byref(config),1,c.byref(count)) and count.value
surface=create_surface(display,config,(I*5)(0x3057,width,0x3056,height,0x3038))
context=create_context(display,config,None,(I*3)(0x3098,2,0x3038))
assert surface and context and make_current(display,surface,surface,context)
create_shader=fn(GL,"glCreateShader",U,U); source=fn(GL,"glShaderSource",None,U,I,c.POINTER(B),P); compile_shader=fn(GL,"glCompileShader",None,U)
get_shader=fn(GL,"glGetShaderiv",None,U,U,c.POINTER(I)); shader_log=fn(GL,"glGetShaderInfoLog",None,U,I,c.POINTER(I),P)
create_program=fn(GL,"glCreateProgram",U); attach=fn(GL,"glAttachShader",None,U,U); bind_attrib=fn(GL,"glBindAttribLocation",None,U,U,B); link=fn(GL,"glLinkProgram",None,U); program_status=fn(GL,"glGetProgramiv",None,U,U,c.POINTER(I)); use=fn(GL,"glUseProgram",None,U)
get_uniform=fn(GL,"glGetUniformLocation",I,U,B); uniform1i=fn(GL,"glUniform1i",None,I,I); uniform1f=fn(GL,"glUniform1f",None,I,F); uniform2f=fn(GL,"glUniform2f",None,I,F,F); uniform3f=fn(GL,"glUniform3f",None,I,F,F,F)
viewport=fn(GL,"glViewport",None,I,I,I,I); enable=fn(GL,"glEnableVertexAttribArray",None,U); pointer=fn(GL,"glVertexAttribPointer",None,U,I,U,U,I,P); draw=fn(GL,"glDrawArrays",None,U,I,I); read_pixels=fn(GL,"glReadPixels",None,I,I,I,I,U,U,P)
def compile_code(kind, shader):
    sh=create_shader(kind); data=B(shader.encode()); source(sh,1,c.byref(data),None); compile_shader(sh)
    ok=I();get_shader(sh,0x8B81,c.byref(ok))
    if not ok.value:
        log=c.create_string_buffer(4096);shader_log(sh,4096,None,log);raise RuntimeError(log.value.decode())
    return sh
file=(root/"src/lib/dust-scene.ts").read_text()
fragment=json.loads(file.split("=",1)[1].strip().rstrip(";"))
vertex=compile_code(0x8B31,"attribute vec2 p; void main(){gl_Position=vec4(p,0.,1.);}")
fragment_shader=compile_code(0x8B30,fragment)
program=create_program();attach(program,vertex);attach(program,fragment_shader);bind_attrib(program,0,b"p");link(program);ok=I();program_status(program,0x8B82,c.byref(ok));assert ok.value
use(program);viewport(0,0,width,height)
vertices=(F*6)(-1,-1,3,-1,-1,3);enable(0);pointer(0,2,0x1406,0,0,c.cast(vertices,P))
def loc(name): return get_uniform(program,name.encode())
uniform2f(loc("r"),width,height)
scenes={
"dunes":(1,2.2,["#1d1a35","#c96f4a","#ffd9a0","#3a1a22"]),
"mist":(1,6.8,["#20384a","#7fa7a8","#f4ead2","#0d1f28"]),
"silk":(0,3.1,["#0b1026","#27407e","#8fb4f2","#f3e9d2"])}
dest=root/"public/scenes";dest.mkdir(exist_ok=True)
for name,(mode,seed,colors) in scenes.items():
    uniform1i(loc("m"),mode);uniform1f(loc("s"),seed)
    for k,color in zip("abcd",colors):uniform3f(loc(k),*(int(color[i:i+2],16)/255 for i in (1,3,5)))
    draw(4,0,3)
    pixels=(c.c_ubyte*(width*height*4))();read_pixels(0,0,width,height,0x1908,0x1401,pixels)
    rgba=bytes(pixels);rows=[]
    for y in range(height-1,-1,-1):
        row=rgba[y*width*4:(y+1)*width*4];rgb=bytearray(width*3);rgb[0::3]=row[0::4];rgb[1::3]=row[1::4];rgb[2::3]=row[2::4];rows.append(rgb)
    ppm=f"P6\n{width} {height}\n255\n".encode()+b"".join(rows)
    subprocess.run(["convert","ppm:-","-quality","84",str(dest/f"{name}.webp")],input=ppm,check=True)
    print(name,(dest/f"{name}.webp").stat().st_size)
