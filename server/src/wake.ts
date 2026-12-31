// Turns a PC of the home on: a "magic packet" to its network card, which goes
// on listening while the PC sleeps, or is off when its settings let it.
// The address of the card comes from the PC itself, never from a phone.

import { createSocket } from "node:dgram";
import { networkInterfaces } from "node:os";
import { logError } from "./util.ts";

const PORT = 9;
export const MAC = /^[0-9a-f]{2}(?::[0-9a-f]{2}){5}$/;

export const magicPacket = (mac: string): Buffer => {
  const card = Buffer.from(mac.replaceAll(":", ""), "hex");
  return Buffer.concat([Buffer.alloc(6, 0xff), ...Array.from({ length: 16 }, () => card)]);
};

/** Where everybody of a network listens. */
export function broadcastOf(address: string, netmask: string): string {
  const mask = netmask.split(".").map(Number);
  return address.split(".").map((part, i) => (Number(part) & mask[i]!) | (~mask[i]! & 255)).join(".");
}

const everywhere = () => ["255.255.255.255", ...Object.values(networkInterfaces()).flat().filter((one) => one && one.family === "IPv4" && !one.internal).map((one) => broadcastOf(one!.address, one!.netmask))];

/** Nobody answers a magic packet: the PC shows itself when it is up. */
export async function wake(macs: string[], to: string[] = [...new Set(everywhere())], port = PORT): Promise<void> {
  const socket = createSocket("udp4");
  await new Promise<void>((done, fail) => socket.once("error", fail).bind(0, () => {
    socket.setBroadcast(true);
    done();
  }));
  socket.on("error", (error) => logError("Wake", error));
  try {
    const packets = macs.map(magicPacket);
    const send = (packet: Buffer, address: string) => new Promise<boolean>((done) => socket.send(packet, port, address, (error) => done(!error)));
    // A packet can get lost: three rounds
    let sent = false;
    for (let round = 0; round < 3; round++) {
      if (round) await new Promise((done) => setTimeout(done, 100));
      for (const all of await Promise.all(packets.flatMap((packet) => to.map((address) => send(packet, address))))) sent ||= all;
    }
    if (!sent) throw new Error("no network to wake a PC on");
  } finally {
    socket.close();
  }
}
