// A program that a test starts ends with the test, also when a time limit or Ctrl-C ends the test.
const running = new Set();
process.on('exit', () => { for (const child of running) child.kill('SIGKILL'); });
for (const [signal, number] of [['SIGHUP', 1], ['SIGINT', 2], ['SIGTERM', 15]]) process.once(signal, () => process.exit(128 + number));

export function held(child) {
  running.add(child);
  child.once('exit', () => running.delete(child));
  return child;
}
