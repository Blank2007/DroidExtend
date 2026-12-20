import sys, json, socket
argv = sys.argv[1:]
s = socket.create_connection(('127.0.0.1', 47123), timeout=10)
s.sendall((json.dumps({'argv': argv, 'cwd': r'D:\probe_test\stage15', 'timeout': 300}) + '\n').encode('utf-8'))
buf = b''; s.settimeout(340)
while b'\n' not in buf:
    c = s.recv(65536)
    if not c: break
    buf += c
s.close()
print(buf.decode('utf-8','replace').strip())
