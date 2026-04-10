use arcis::*;

#[encrypted]
mod circuits {
    use arcis::*;

    #[instruction]
    pub fn wrap(plaintext_tokens: u64, enc: Shared) -> Enc<Shared, u64> {
        // Creates an encrypted balance from public tokens
        enc.from_arcis(plaintext_tokens)
    }

    #[instruction]
    pub fn transfer(
        sender_balance: Enc<Shared, u64>, 
        receiver_balance: Enc<Shared, u64>, 
        amount: u64
    ) -> (u8, Enc<Shared, u64>, Enc<Shared, u64>) {
        let sender_inner = sender_balance.to_arcis();
        let receiver_inner = receiver_balance.to_arcis();

        // Check if sender has enough funds
        let success = if sender_inner >= amount { 1u8 } else { 0u8 };
        
        // Both branches execute; logic depends on secret success flag
        let actual_transfer = if success == 1 { amount } else { 0u64 };

        let new_sender = sender_inner - actual_transfer;
        let new_receiver = receiver_inner + actual_transfer;

        (
            success.reveal(), 
            sender_balance.owner.from_arcis(new_sender), 
            receiver_balance.owner.from_arcis(new_receiver)
        )
    }

    #[instruction]
    pub fn unwrap(balance: Enc<Shared, u64>, amount: u64) -> (u8, u64, Enc<Shared, u64>) {
        let balance_inner = balance.to_arcis();
        
        let success = if balance_inner >= amount { 1u8 } else { 0u8 };
        let amount_to_release = if success == 1 { amount } else { 0u64 };
        let new_balance = balance_inner - amount_to_release;

        // Reveal success and amount so Solana knows how many SPL tokens to release
        (
            success.reveal(),
            amount_to_release.reveal(),
            balance.owner.from_arcis(new_balance)
        )
    }
}