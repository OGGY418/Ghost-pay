import * as anchor from "@coral-xyz/anchor";
import { Program } from "@coral-xyz/anchor";
import { PublicKey, Keypair, LAMPORTS_PER_SOL } from "@solana/web3.js";
import { Ghostpay } from "../target/types/ghostpay";
import { randomBytes } from "crypto";
import {
  awaitComputationFinalization,
  getCompDefAccOffset,
  getArciumAccountBaseSeed,
  getArciumProgramId,
  buildFinalizeCompDefTx,
  deserializeLE,
  getMXEPublicKey,
  getMXEAccAddress,
  getMempoolAccAddress,
  getCompDefAccAddress,
  getExecutingPoolAccAddress,
  getComputationAccAddress,
  getClusterAccAddress,
  x25519,
} from "@arcium-hq/client";
import {
  TOKEN_PROGRAM_ID,
  ASSOCIATED_TOKEN_PROGRAM_ID,
  createMint,
  createAssociatedTokenAccount,
  mintTo,
  getAccount,
} from "@solana/spl-token";
import * as fs from "fs";
import * as os from "os";
import { expect } from "chai";

describe("Ghostpay", () => {
  // --- CONFIGURATION ---
  const clusterOffset = 456; // Devnet v0.6.3 cluster offset
  const clusterAccount = getClusterAccAddress(clusterOffset);

  anchor.setProvider(anchor.AnchorProvider.env());
  const program = anchor.workspace.Ghostpay as Program<Ghostpay>;
  const provider = anchor.getProvider() as anchor.AnchorProvider;

  let mint: PublicKey;
  let manager: Keypair;
  let employee: Keypair;
  let managerTokenAcc: PublicKey;
  let employeeTokenAcc: PublicKey;
  let vaultTokenAcc: PublicKey;
  let vaultAuthority: PublicKey;
  
  let managerPrivKey: Uint8Array;
  let managerPubKey: Uint8Array;
  let mxePubKey: Uint8Array;

  before(async () => {
    // 1. Load your devnet wallet
    manager = readKpJson(`/home/chakradhar/devnet-wallet.json`);
    employee = Keypair.generate();

    console.log("Using Manager Wallet:", manager.publicKey.toString());

    // 2. Setup SPL Tokens
    mint = await createMint(provider.connection, manager, manager.publicKey, null, 6);
    managerTokenAcc = await createAssociatedTokenAccount(provider.connection, manager, mint, manager.publicKey);
    employeeTokenAcc = await createAssociatedTokenAccount(provider.connection, manager, mint, employee.publicKey);

    [vaultAuthority] = PublicKey.findProgramAddressSync([Buffer.from("vault")], program.programId);
    
    vaultTokenAcc = await createAssociatedTokenAccount(
      provider.connection,
      manager,
      mint,
      vaultAuthority,
      { commitment: "confirmed" },
      TOKEN_PROGRAM_ID,
      ASSOCIATED_TOKEN_PROGRAM_ID,
      true 
    );

    // 3. Arcium Encryption Setup
    mxePubKey = await getMXEPublicKeyWithRetry(provider, program.programId);
    managerPrivKey = x25519.utils.randomSecretKey();
    managerPubKey = x25519.getPublicKey(managerPrivKey);

    // 4. Initialize Computation Definitions on Devnet (Runs once)
    console.log("Verifying Computation Definitions...");
    await initCompDef(program, manager, "wrap");
    await initCompDef(program, manager, "transfer");
    await initCompDef(program, manager, "unwrap");
  });

  it("Wraps tokens (Public -> Private)", async () => {
    const amount = new anchor.BN(1000_000);
    await mintTo(provider.connection, manager, mint, managerTokenAcc, manager.publicKey, amount.toNumber());

    const nonce = randomBytes(16);
    const computationOffset = new anchor.BN(randomBytes(8), "hex");
    const [balancePDA] = PublicKey.findProgramAddressSync(
      [Buffer.from("balance"), manager.publicKey.toBuffer()],
      program.programId
    );

    await program.methods
      .wrap(computationOffset, amount, Array.from(managerPubKey), new anchor.BN(deserializeLE(nonce).toString()))
      .accountsPartial({
        payer: manager.publicKey,
        userTokenAccount: managerTokenAcc,
        vaultTokenAccount: vaultTokenAcc,
        encryptedBalanceAccount: balancePDA,
        computationAccount: getComputationAccAddress(clusterOffset, computationOffset),
        clusterAccount,
        mxeAccount: getMXEAccAddress(program.programId),
        mempoolAccount: getMempoolAccAddress(clusterOffset),
        executingPool: getExecutingPoolAccAddress(clusterOffset),
        compDefAccount: getCompDefAccAddress(program.programId, Buffer.from(getCompDefAccOffset("wrap")).readUInt32LE()),
      })
      .rpc();

    await awaitComputationFinalization(provider, computationOffset, program.programId);
    console.log("✅ Wrap Successful");
  });

  it("Transfers payroll privately", async () => {
    const transferAmount = new anchor.BN(500_000);
    const computationOffset = new anchor.BN(randomBytes(8), "hex");

    const [managerBalancePDA] = PublicKey.findProgramAddressSync(
        [Buffer.from("balance"), manager.publicKey.toBuffer()],
        program.programId
      );
    const [employeeBalancePDA] = PublicKey.findProgramAddressSync(
      [Buffer.from("balance"), employee.publicKey.toBuffer()],
      program.programId
    );

    await program.methods
      .transferPayroll(computationOffset, transferAmount)
      .accountsPartial({
        senderAccount: managerBalancePDA,
        receiverAccount: employeeBalancePDA,
        computationAccount: getComputationAccAddress(clusterOffset, computationOffset),
        clusterAccount,
        mxeAccount: getMXEAccAddress(program.programId),
        mempoolAccount: getMempoolAccAddress(clusterOffset),
        executingPool: getExecutingPoolAccAddress(clusterOffset),
        compDefAccount: getCompDefAccAddress(program.programId, Buffer.from(getCompDefAccOffset("transfer")).readUInt32LE()),
      })
      .rpc();

    await awaitComputationFinalization(provider, computationOffset, program.programId);
    console.log("✅ Transfer Successful");
  });

  it("Unwraps tokens", async () => {
    const unwrapAmount = new anchor.BN(200_000); 
    const computationOffset = new anchor.BN(randomBytes(8), "hex");
    const [balancePDA] = PublicKey.findProgramAddressSync(
      [Buffer.from("balance"), manager.publicKey.toBuffer()],
      program.programId
    );

    const balanceBefore = (await getAccount(provider.connection, managerTokenAcc)).amount;

    await program.methods
      .unwrapPayroll(computationOffset, unwrapAmount)
      .accountsPartial({
        encryptedBalanceAccount: balancePDA,
        userTokenAccount: managerTokenAcc,
        vaultTokenAccount: vaultTokenAcc,
        vaultAuthority: vaultAuthority,
        computationAccount: getComputationAccAddress(clusterOffset, computationOffset),
        clusterAccount,
        mxeAccount: getMXEAccAddress(program.programId),
        mempoolAccount: getMempoolAccAddress(clusterOffset),
        executingPool: getExecutingPoolAccAddress(clusterOffset),
        compDefAccount: getCompDefAccAddress(program.programId, Buffer.from(getCompDefAccOffset("unwrap")).readUInt32LE()),
      })
      .rpc();

    await awaitComputationFinalization(provider, computationOffset, program.programId);
    
    const balanceAfter = (await getAccount(provider.connection, managerTokenAcc)).amount;
    expect(Number(balanceAfter)).to.equal(Number(balanceBefore) + unwrapAmount.toNumber());
    console.log("✅ Unwrap Successful");
  });

  // --- HELPER FUNCTIONS ---

  async function initCompDef(program: Program<Ghostpay>, payer: Keypair, name: string) {
    const offset = getCompDefAccOffset(name);
    const baseSeed = getArciumAccountBaseSeed("ComputationDefinitionAccount");
    const compDefPDA = PublicKey.findProgramAddressSync(
      [baseSeed, program.programId.toBuffer(), offset],
      getArciumProgramId()
    )[0];

    const info = await provider.connection.getAccountInfo(compDefPDA);
    if (!info) {
        console.log(`Initializing Definition: ${name}...`);
        await program.methods.initCompDefs()
        .accountsPartial({
            payer: payer.publicKey,
            compDefAccount: compDefPDA,
            mxeAccount: getMXEAccAddress(program.programId),
        })
        .signers([payer])
        .rpc();

        const finalizeTx = await buildFinalizeCompDefTx(provider, Buffer.from(offset).readUInt32LE(), program.programId);
        finalizeTx.feePayer = payer.publicKey;
        finalizeTx.recentBlockhash = (await provider.connection.getLatestBlockhash()).blockhash;
        finalizeTx.sign(payer);
        await provider.connection.sendRawTransaction(finalizeTx.serialize());
    }
  }
});

function readKpJson(path: string): Keypair {
  const file = fs.readFileSync(path);
  return Keypair.fromSecretKey(new Uint8Array(JSON.parse(file.toString())));
}

async function getMXEPublicKeyWithRetry(
  provider: anchor.AnchorProvider,
  programId: PublicKey,
  maxRetries: number = 10
): Promise<Uint8Array> {
  for (let i = 0; i < maxRetries; i++) {
    try {
      const key = await getMXEPublicKey(provider, programId);
      if (key) return key;
    } catch (e) {}
    await new Promise(r => setTimeout(r, 2000));
  }
  throw new Error("Could not fetch MXE Key from Devnet. Ensure 'arcium deploy' finished successfully.");
}