// A program that a test starts ends with the test, also when a time limit or Ctrl-C ends the test.
const running = new Map();
process.on('exit', () => {
  for (const [child, rest] of running) {
    child.kill('SIGKILL');
    rest();
  }
});
for (const [signal, number] of [['SIGHUP', 1], ['SIGINT', 2], ['SIGTERM', 15]]) process.once(signal, () => process.exit(128 + number));

/** `rest` ends what the program itself has started, which a killed program can end no more. */
export function held(child, rest = () => {}) {
  running.set(child, rest);
  child.once('exit', () => running.delete(child));
  return child;
}
