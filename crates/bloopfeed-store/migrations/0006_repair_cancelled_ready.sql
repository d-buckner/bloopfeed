UPDATE episodes SET status = 'ready' WHERE processed_audio_path IS NOT NULL AND status = 'idle';
