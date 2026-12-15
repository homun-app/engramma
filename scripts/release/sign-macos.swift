// SPDX-License-Identifier: Apache-2.0
// The private P-256 key stays in this Mac's login keychain.
import Foundation
import Security
import CryptoKit

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}
let args = CommandLine.arguments
guard args.count == 2, ["init", "public", "sign"].contains(args[1]) else {
    fail("Usage: swift sign-macos.swift init|public|sign")
}
let label = "app.homun.engramma.release.mac.v1"
let query: [String: Any] = [
    kSecClass as String: kSecClassKey,
    kSecAttrKeyClass as String: kSecAttrKeyClassPrivate,
    kSecAttrKeyType as String: kSecAttrKeyTypeECSECPrimeRandom,
    kSecAttrApplicationTag as String: Data(label.utf8),
    kSecReturnRef as String: true
]
var result: CFTypeRef?
let status = SecItemCopyMatching(query as CFDictionary, &result)
var error: Unmanaged<CFError>?
let key: SecKey
if status == errSecItemNotFound && args[1] == "init" {
    let attributes: [String: Any] = [
        kSecAttrKeyType as String: kSecAttrKeyTypeECSECPrimeRandom,
        kSecAttrKeySizeInBits as String: 256,
        kSecPrivateKeyAttrs as String: [
            kSecAttrIsPermanent as String: true,
            kSecAttrIsExtractable as String: false,
            kSecAttrLabel as String: label,
            kSecAttrApplicationTag as String: Data(label.utf8)
        ] as [String: Any]
    ]
    guard let created = SecKeyCreateRandomKey(attributes as CFDictionary, &error) else {
        fail("Key generation failed: \(String(describing: error?.takeRetainedValue()))")
    }
    key = created
} else {
    guard status == errSecSuccess, let result else { fail("Release key unavailable (\(status))") }
    key = result as! SecKey
}
if args[1] == "sign" {
    let message = FileHandle.standardInput.readDataToEndOfFile()
    guard message.starts(with: Data("engramma-macos-v1\n".utf8)),
          let signature = SecKeyCreateSignature(key, .ecdsaSignatureMessageX962SHA256,
                                                message as CFData, &error) else {
        fail("Release signing failed")
    }
    FileHandle.standardOutput.write(signature as Data)
} else {
    guard let pub = SecKeyCopyPublicKey(key),
          let raw = SecKeyCopyExternalRepresentation(pub, &error) else { fail("Public key unavailable") }
    print(try P256.Signing.PublicKey(x963Representation: raw as Data).pemRepresentation)
}
