## Ghostpay: Decentralised Private Payroll on Arcium
Ghostpay is a privacy-first payroll management system built on the Solana blockchain and powered by the Arcium encrypted network. It solves the critical issue of financial transparency on public ledgers, allowing organizations to manage salaries and distributions without exposing sensitive compensation data to the public.

## Project Overview
In a standard Web3 environment, sending a payment reveals the sender, recipient, and amount to anyone with a block explorer. Ghostpay utilizes Multi-Party Computation (MPC) via the Arcis SDK to shield these details. Tokens are moved from a public state into a "shielded" state, where they are managed by decentralized MPC nodes that perform computations on encrypted data without ever seeing the underlying values.

## Key Features
Token Shielding (Wrap): Users can deposit public SPL tokens into the Ghostpay vault, converting them into a private, encrypted balance.

Confidential Transfers (Payroll): Employers can distribute funds to multiple recipients. The transaction details—including amount and recipient identity—remain hidden from the public blockchain.

Secure Withdrawal (Unwrap): Shielded tokens can be converted back into public SPL tokens and withdrawn to a standard Solana wallet at any time.

MPC-Backed Security: All private logic is executed across Arcium Cluster 456, ensuring 128-bit security and post-quantum resistance using the Rescue CTR Cipher.

## Technical Architecture
The project consists of two core components:

Solana Program (MXE): Acts as the public gateway and vault, handling token deposits and queuing computation requests.

Arcium Circuits: Rust-based confidential instructions (Confidential-IX) that define the private logic for balance updates and transfers.

***Built in rust & typescript***
