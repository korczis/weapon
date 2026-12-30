/*
 * weapon — the operations of /console as tools for the agent of the reader's browser (WebMCP).
 *
 * Nothing here names an operation. `hello` of /live brings the tools as the MCP server publishes
 * them, and a call goes the way of the form: the same request, token, door and engagement. A page
 * tool is easier to misuse than a form, because the agent also reads what scanned hosts wrote. So
 * only an operation that reads runs at once. Any other waits until the person at the page allows
 * that one call, and one that sends packets is refused unless exactly it was planned here before.
 */
(function () {
  'use strict';

  /** Every answer says that it may hold the words of strangers. A refusal is an answer too. */
  const OUTPUT = {
    type: 'object',
    required: ['untrusted', 'about'],
    properties: { untrusted: { type: 'boolean' }, about: { type: 'string' }, answer: {}, refused: { type: 'string' } },
  };

  /**
   * The two shapes of the interface: the specification's (https://webmachinelearning.github.io/webmcp/,
   * read on 2026-12-30) and the one Chrome had on that day. Each says whether the browser has it, how
   * a tool is registered until `signal` aborts, and how another script of the page would call it.
   */
  const SHAPES = [
    {
      api: 'window.toolManager',
      here: () => window.toolManager,
      register: (manager, { name, description, inputSchema, reads, execute }, signal) => manager.registerTool({
        name, execute, signal,
        naturalLanguageProperties: {
          description, inputSchema, outputSchema: OUTPUT,
          annotations: { effectHint: reads ? 'none' : 'consequential', outputTrustHint: 'untrusted', audienceHint: 'user' },
        },
      }),
      sample: (name, input) => `const source = new ToolSource(window);\nsource.onchange = async () => {\n  const tool = source.tools.find((one) => one.name === '${name}');\n  console.log(await tool.execute(${input}));\n};`,
    },
    {
      api: 'document.modelContext',
      here: () => document.modelContext,
      register: (context, { name, description, inputSchema, reads, execute }, signal) => context.registerTool({
        name, description, inputSchema, outputSchema: OUTPUT, execute,
        annotations: { readOnlyHint: reads, consequentialHint: !reads, untrustedContentHint: true },
      }, { signal }),
      sample: (name, input) => `const tools = await document.modelContext.getTools();\nconst tool = tools.find((one) => one.name === '${name}');\nawait document.modelContext.executeTool(tool, ${input});`,
    },
  ];
  const found = () => SHAPES.find((shape) => shape.here()?.registerTool);

  /** The same for the same values, in whatever order they were written. */
  const same = (value) => JSON.stringify(value, (_, one) => (one && typeof one === 'object' && !Array.isArray(one)
    ? Object.fromEntries(Object.entries(one).sort(([a], [b]) => (a < b ? -1 : 1))) : one));

  /**
   * Offers `tools` until `signal` aborts. `send(operation, input)` asks the server. `consent(call)`
   * settles when the person at the page decides, and rejects when they refuse. Gives the interface
   * and what the browser would not register, or nothing in a browser that has no WebMCP.
   */
  async function offer({ tools, operations, send, consent, words, signal }) {
    const shape = found();
    if (!shape) return null;
    const plans = new Map();

    async function run({ name, effect, input: schema }, tool, input, cancelled) {
      const until = AbortSignal.any([signal, cancelled].filter(Boolean));
      if (until.aborted) throw new Error(words.agent_gone);
      if (effect === 'read') return send(name, input);
      const { plan, ...asked } = input;
      const plannable = 'plan' in (schema.properties || {});
      if (plannable && plan === true) {
        const told = await send(name, input);
        plans.set(same(asked), told);
        return told;
      }
      const planned = plans.get(same(asked));
      if (plannable && !planned) throw new Error(words.agent_plan_first);
      // One plan starts one scan, also when two calls wait for the person at once.
      plans.delete(same(asked));
      await consent({ tool, effect, input: asked, planned, until });
      return send(name, plannable ? { ...asked, plan: false } : input);
    }

    const each = tools.map((tool) => {
      const operation = operations.find((one) => one.name === tool._meta['weapon/operation']);
      const execute = async (input, options) => {
        const told = { untrusted: true, about: words.untrusted };
        try {
          return { ...told, answer: await run(operation, tool.name, input || {}, options?.signal) };
        } catch (e) {
          return { ...told, refused: e.message };
        }
      };
      return shape.register(shape.here(), { ...tool, reads: operation.effect === 'read', execute }, signal);
    });
    const ends = await Promise.allSettled(each);
    return { api: shape.api, refused: ends.flatMap(({ reason }) => (reason ? [reason.message] : [])) };
  }

  /** A value as Rhai writes it. */
  function rhai(value) {
    if (Array.isArray(value)) return `[${value.map(rhai).join(', ')}]`;
    if (value && typeof value === 'object') return `#{ ${Object.entries(value).map(([key, one]) => `${JSON.stringify(key)}: ${rhai(one)}`).join(', ')} }`;
    return value === null ? '()' : JSON.stringify(value);
  }

  /** One call on every surface, from the same input. */
  function samples(name, tool, input) {
    const quoted = JSON.stringify(input).replaceAll("'", "'\\''");
    const request = { jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: tool, arguments: input } };
    return {
      HTTP: `curl -H "authorization: Bearer $WEAPON_LOCAL_TOKEN" \\\n  -H 'content-type: application/json' \\\n  ${location.origin}/${name} -d '${quoted}'`,
      MCP: JSON.stringify(request, null, 2),
      Rhai: `operate(${JSON.stringify(name)}, ${rhai(input)})`,
      WebMCP: (found() || SHAPES[0]).sample(tool, JSON.stringify(input, null, 2)),
    };
  }

  window.weaponTools = { offer, samples };
})();
