// A management system that is none: it answers as Microsoft documents it for Defender for Endpoint, and no device
// stands behind it. The browser suite asks `weapon serve` to send a measure to it.

import { createServer } from 'node:http';

export const DEVICE = { id: 'd'.repeat(40), computerDnsName: 'desk-1.example.com', healthStatus: 'Active', onboardingStatus: 'onboarded', lastSeen: '2027-01-02T09:00:00Z' };

/** `status` is what it says of every measure from now on; `lose` takes the next one and never answers. */
export async function simulated() {
  const world = { status: 'Pending', lose: false, sent: [] };
  const answer = (path, body) => {
    if (path.endsWith('/token')) return { access_token: 'constructed' };
    if (path.endsWith('/isolate')) {
      const action = { id: `s-${world.sent.length + 1}`, type: 'Isolate', machineId: DEVICE.id, requestorComment: JSON.parse(body).Comment };
      world.sent.push(action);
      return { ...action, status: 'Pending' };
    }
    if (path === '/api/machineactions') return { value: world.sent.map((one) => ({ ...one, status: world.status })) };
    if (path.startsWith('/api/machineactions/')) return { ...world.sent.find((one) => path.endsWith(one.id)), status: world.status };
    return DEVICE;
  };
  const server = createServer(async (ask, res) => {
    let body = '';
    for await (const part of ask) body += part;
    const told = answer(new URL(ask.url, 'http://x').pathname, body);
    if (world.lose && ask.url.endsWith('/isolate')) {
      res.destroy();
      return;
    }
    res.setHeader('content-type', 'application/json').end(JSON.stringify(told));
  });
  await new Promise((done) => { server.listen(0, '127.0.0.1', done); });
  return { world, url: `http://127.0.0.1:${server.address().port}`, end: () => server.close() };
}
