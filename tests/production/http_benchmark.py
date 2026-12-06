"""Loopback HTTP/1 benchmark of an already-running release server. No assertions
about production capacity: records end-to-end warm connection latency and throughput.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import http.client
import json
import platform
import statistics
import time
from urllib.parse import urlsplit

parser = argparse.ArgumentParser()
parser.add_argument('--url', default='http://127.0.0.1:3000/dashboard?initial=7')
parser.add_argument('--requests', type=int, default=500)
parser.add_argument('--output')
args = parser.parse_args()
url = urlsplit(args.url)
assert url.scheme == 'http' and url.hostname in ('127.0.0.1','localhost'), 'benchmark loopback HTTP only'
assert args.requests >= 8
route = url.path + ('?' + url.query if url.query else '')
results = []
for clients in (1, 8):
    def worker(count):
        connection = http.client.HTTPConnection(url.hostname,url.port or 80,timeout=10)
        samples=[]
        try:
            for index in range(count + 5):
                started=time.perf_counter_ns()
                connection.request('GET',route,headers={'Accept':'text/html'})
                response=connection.getresponse()
                body=response.read()
                assert response.status==200 and b'__rex_state' in body
                elapsed=(time.perf_counter_ns()-started)/1e6
                if index>=5: samples.append(elapsed)
        finally:
            connection.close()
        return samples
    started=time.perf_counter()
    with ThreadPoolExecutor(max_workers=clients) as executor:
        batches=list(executor.map(worker,[args.requests//clients + (i<args.requests%clients) for i in range(clients)]))
    elapsed=time.perf_counter()-started
    samples=sorted(sample for batch in batches for sample in batch)
    results.append({'clients':clients,'measured_requests':len(samples),'warmup_requests':5*clients,'elapsed_seconds_including_warmup':round(elapsed,4),'requests_per_second_including_warmup':round((len(samples)+5*clients)/elapsed,1),'median_ms':round(statistics.median(samples),4),'p95_ms':round(samples[int(.95*(len(samples)-1))],4),'p99_ms':round(samples[int(.99*(len(samples)-1))],4)})
report={'platform':platform.platform(),'machine':platform.machine(),'url_path':route,'transport':'loopback HTTP/1 warm persistent connections','results':results}
text=json.dumps(report,indent=2)
print(text)
if args.output:
    with open(args.output,'w') as output: output.write(text+'\n')
