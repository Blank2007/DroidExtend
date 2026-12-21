# -*- coding: utf-8 -*-
import os, sys, time, json, subprocess, urllib.request
sys.path.insert(0, r'D:\probe_test\stage11-e2e')
import common11 as c, harness11 as h
OUT = r'D:\probe_test\stage17\quick17b'
os.makedirs(OUT, exist_ok=True)
def note(m): print(m, flush=True)
data = os.path.join(OUT, 'data')
os.makedirs(data, exist_ok=True)
c.prepare_data_dir(data, {'mode':'mirror','fps':60,'backend':'auto','encoder':'hevc_amf','bitrate_mbps':40,'rate_control':'cbr','quality':20,'preset':'p1','draw_mouse':True,'log_verbose':True,'close_action':'quit','check_updates':False,'notify':False,'auto_stream':False,'match_phone':False,'touch':False,'capture_gpu':'1|AMD Radeon(TM) 610M','privacy_accepted':'1','language':'zh','window':'1322x988+320+320'})
if c.list_stage_processes(): c.kill_stage_processes(note)
h.ensure_unlocked(note)
c.adb(['reverse','--remove-all'], timeout=15)
c.start_phone_app(note)
os.environ['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS'] = '--remote-debugging-port=9222'
proc = c.launch_gui(data)
hwnd = h.find_pid_window(proc.pid, timeout=30)
note('hwnd=%s pid=%s' % (hwnd, proc.pid))
time.sleep(3.0)
h.snap(hwnd, OUT, '01_main_before.png')
try:
    print('CDP:', urllib.request.urlopen('http://127.0.0.1:9222/json', timeout=3).read().decode()[:800], flush=True)
except Exception as e:
    note('CDP error: %r' % (e,))
pat, _ = h.start_stream_and_wait(data, hwnd, log=note, timeout=70)
note('start pat=%r' % (pat,))
time.sleep(6.0)
h.snap(hwnd, OUT, '02_main_stream.png')
txt = c.readlog(data)
for l in txt.splitlines():
    if any(k in l for k in ('采集显卡','ddagrab','gdigrab','原生采集','编码器','ffmpeg','回退','跳过','采集方式','first frame','投屏已开始')):
        note('LOG: ' + l)
note('STATS: ' + str(c.parse_host_stats(txt)[-3:]))
try:
    print('CDP2:', urllib.request.urlopen('http://127.0.0.1:9222/json', timeout=3).read().decode()[:800], flush=True)
except Exception as e:
    note('CDP2 error: %r' % (e,))
c.stop_stream_click(hwnd, data, log=note)
time.sleep(1.0)
gq = c.graceful_quit(proc, hwnd, data, log=note)
note('quit=%r' % (gq,))
c.adb(['reverse','--remove-all'], timeout=15)