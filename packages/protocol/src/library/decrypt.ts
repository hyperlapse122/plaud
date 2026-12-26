import { decryptAudio, isEncryptedAudio } from "../audio.js";

/** Turns an original recording into playable Ogg audio, or throws. */
export type Decrypt = (original: Uint8Array) => Uint8Array;

/** Decrypts with the private key of the account. Audio that is not encrypted stays as it is. */
export function rsaDecryptor(privateKeyPem: string): Decrypt {
  return (original) =>
    isEncryptedAudio(original) ? decryptAudio(original, privateKeyPem) : original;
}
