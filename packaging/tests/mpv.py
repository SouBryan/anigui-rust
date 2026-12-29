"""Carrega o libmpv indicado e decodifica um vídeo gerado pelo próprio FFmpeg."""
import ctypes as c, sys

class Event(c.Structure):
    _fields_ = [("id", c.c_int), ("error", c.c_int), ("userdata", c.c_uint64), ("data", c.c_void_p)]

class End(c.Structure):
    _fields_ = [("reason", c.c_int), ("error", c.c_int)]

m = c.CDLL(sys.argv[1])
m.mpv_create.restype = c.c_void_p
m.mpv_initialize.argtypes = [c.c_void_p]
m.mpv_set_option_string.argtypes = [c.c_void_p, c.c_char_p, c.c_char_p]
m.mpv_command.argtypes = [c.c_void_p, c.POINTER(c.c_char_p)]
m.mpv_wait_event.argtypes = [c.c_void_p, c.c_double]
m.mpv_wait_event.restype = c.POINTER(Event)
h = m.mpv_create()
for key, value in ((b"vo", b"null"), (b"ao", b"null")):
    m.mpv_set_option_string(h, key, value)
assert m.mpv_initialize(h) == 0, "mpv_initialize falhou"
assert m.mpv_command(h, (c.c_char_p * 3)(b"loadfile", b"av://lavfi:testsrc=duration=1", None)) == 0
while True:
    event = m.mpv_wait_event(h, 30).contents
    assert event.id != 0, "sem resposta do mpv"
    if event.id == 7:
        end = c.cast(event.data, c.POINTER(End)).contents
        assert end.reason == 0, f"fim com motivo {end.reason}, erro {end.error}"
        print("OK: vídeo decodificado com", sys.argv[1])
        break
