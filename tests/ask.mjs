/** What `ask` answers, asked again after a server's fault or a lost connection: at most twice, each
 * time told. An address that is not there is an answer, and a fault that stays is the last one. */
export async function patient(what, ask, { pause = 2000, say = console.log } = {}) {
  for (let left = 2; ; left--) {
    const { answer, lost } = await ask().then((answer) => ({ answer }), (lost) => ({ lost }));
    const why = lost ? lost.message.split('\n')[0] : `HTTP ${answer?.status()}`;
    if (!left || !(lost || answer?.status() >= 500)) {
      if (lost) throw lost;
      return answer;
    }
    say(`  again ${what}: ${why}`);
    await new Promise((done) => setTimeout(done, pause));
  }
}
