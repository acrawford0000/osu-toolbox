// Exchange complete data-only descriptions, including host candidates, in two private messages.
const maxBytes = 16_384;
const channelName = 'toolbox-player-v1';

export class InvalidCode extends Error {}

async function encode(id: string, description: RTCSessionDescription) {
  const bytes = new Blob([JSON.stringify({ id, ...description.toJSON() })])
    .stream()
    .pipeThrough(new CompressionStream('gzip'));
  const data = new Uint8Array(await new Response(bytes).arrayBuffer());
  return 'OT1-' + btoa(String.fromCharCode(...data));
}

async function decode(input: string, type: 'offer' | 'answer', invite?: string) {
  try {
    const code = input.trim();
    if (code.length > maxBytes || !code.startsWith('OT1-')) throw new InvalidCode();
    const data = Uint8Array.from(atob(code.slice(4)), (c) => c.charCodeAt(0));
    const reader = new Blob([data])
      .stream()
      .pipeThrough(new DecompressionStream('gzip'))
      .getReader();
    // Bound the decoded size too, before parsing anything supplied by a peer.
    const bytes = new Uint8Array(maxBytes);
    let size = 0;
    try {
      while (true) {
        const { done, value } = await reader.read();
        if (done) break;
        bytes.set(value, size);
        size += value.length;
      }
    } finally {
      await reader.cancel();
    }
    const { id, type: kind, sdp } = JSON.parse(new TextDecoder().decode(bytes.subarray(0, size)));
    if (
      typeof id !== 'string' ||
      !/^[0-9a-f-]{36}$/.test(id) ||
      (invite && id !== invite) ||
      kind !== type ||
      typeof sdp !== 'string'
    )
      throw new InvalidCode();
    const lines = sdp.split(/[\r\n]+/);
    const media = lines.filter((line) => line.startsWith('m='));
    const candidates = lines.filter((line) => line.startsWith('a=candidate:'));
    if (
      media.length !== 1 ||
      !media[0]?.startsWith('m=application ') ||
      !candidates.length ||
      candidates.some((line) => !line.includes(' typ host '))
    )
      throw new InvalidCode();
    return { id, description: { type, sdp } };
  } catch {
    throw new InvalidCode();
  }
}

export function createPeer(
  open: (channel: RTCDataChannel) => void,
  ended: (message: string) => void,
) {
  const connection = new RTCPeerConnection({ iceServers: [] });
  // Negotiate one known channel on both ends. Never request cameras, microphones or video tracks.
  const channel = connection.createDataChannel(channelName, { negotiated: true, id: 0 });
  channel.binaryType = 'arraybuffer';
  let id: string = crypto.randomUUID();
  let closed = false;
  let timer: ReturnType<typeof setTimeout>;

  function timeout(ms: number) {
    clearTimeout(timer);
    timer = setTimeout(
      () => finish('Pairing timed out. Check the LAN or VPN and use a new invite.'),
      ms,
    );
  }

  function close() {
    if (closed) return;
    closed = true;
    clearTimeout(timer);
    channel.close();
    connection.close();
  }

  function finish(message: string) {
    if (closed) return;
    close();
    ended(message);
  }

  function lost() {
    finish('Connection lost. Check the LAN or VPN and use a new invite.');
  }

  channel.onopen = () => {
    if (closed) return;
    clearTimeout(timer);
    open(channel);
  };
  channel.onclose = () => finish('Disconnected. Use a new invite to reconnect.');
  channel.onerror = lost;
  connection.onconnectionstatechange = () => {
    if (['failed', 'disconnected', 'closed'].includes(connection.connectionState)) lost();
  };

  async function local(description: RTCSessionDescriptionInit) {
    await connection.setLocalDescription(description);
    if (connection.iceGatheringState !== 'complete') {
      await new Promise<void>((resolve) => {
        function done() {
          clearTimeout(limit);
          connection.removeEventListener('icegatheringstatechange', check);
          resolve();
        }
        function check() {
          if (connection.iceGatheringState === 'complete') done();
        }
        const limit = setTimeout(done, 5000);
        connection.addEventListener('icegatheringstatechange', check);
      });
    }
    const gathered = connection.localDescription;
    if (closed || !gathered?.sdp.includes('a=candidate:')) throw new Error();
    timeout(180_000);
    return encode(id, gathered);
  }

  return {
    close,
    async invite() {
      return local(await connection.createOffer());
    },
    async reply(code: string) {
      const offer = await decode(code, 'offer');
      if (closed) throw new Error();
      id = offer.id;
      await connection.setRemoteDescription(offer.description);
      return local(await connection.createAnswer());
    },
    async connect(code: string) {
      const answer = await decode(code, 'answer', id);
      if (closed) throw new Error();
      await connection.setRemoteDescription(answer.description);
      if (!closed && channel.readyState !== 'open') timeout(30_000);
    },
  };
}
