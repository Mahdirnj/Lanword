use crate::model::{Packet, Result};
use snow::{Builder, Keypair, TransportState};
use std::{
    io::{Read, Write},
    net::TcpStream,
    time::Duration,
};

const PATTERN: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";
const PROLOGUE: &[u8] = b"Lanword/1";
const MAX_FRAME: usize = 65535;
pub const CHUNK: usize = 32 * 1024;

pub fn identity() -> Result<Keypair> {
    Ok(Builder::new(PATTERN.parse()?).generate_keypair()?)
}

fn write_frame(stream: &mut TcpStream, data: &[u8]) -> Result<()> {
    stream.write_all(&u16::try_from(data.len())?.to_be_bytes())?;
    stream.write_all(data)?;
    Ok(())
}

fn read_frame(stream: &mut TcpStream, buffer: &mut [u8]) -> Result<usize> {
    let mut length = [0; 2];
    stream.read_exact(&mut length)?;
    let length = usize::from(u16::from_be_bytes(length));
    if length == 0 || length > buffer.len() {
        return Err("invalid frame length".into());
    }
    stream.read_exact(&mut buffer[..length])?;
    Ok(length)
}

pub struct Channel {
    stream: TcpStream,
    cipher: TransportState,
    buffer: Vec<u8>,
    output: Vec<u8>,
    pub peer: String,
}

impl Channel {
    pub fn connect(mut stream: TcpStream, private: &[u8], expected: Option<&str>) -> Result<Self> {
        // Windows can inherit nonblocking mode from the listening socket.
        // The framed handshake uses blocking reads with explicit timeouts.
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(Duration::from_secs(8)))?;
        stream.set_write_timeout(Some(Duration::from_secs(8)))?;
        stream.set_nodelay(true)?;
        let builder = Builder::new(PATTERN.parse()?)
            .prologue(PROLOGUE)?
            .local_private_key(private)?;
        let mut wire = [0; 256];
        let mut empty = [0; 256];
        let handshake = if let Some(expected) = expected {
            let mut handshake = builder.build_initiator()?;
            let n = handshake.write_message(&[], &mut wire)?;
            write_frame(&mut stream, &wire[..n])?;
            let n = read_frame(&mut stream, &mut wire)?;
            handshake.read_message(&wire[..n], &mut empty)?;
            if handshake.get_remote_static().map(hex::encode).as_deref() != Some(expected) {
                return Err("peer identity mismatch".into());
            }
            let n = handshake.write_message(&[], &mut wire)?;
            write_frame(&mut stream, &wire[..n])?;
            handshake
        } else {
            let mut handshake = builder.build_responder()?;
            let n = read_frame(&mut stream, &mut wire)?;
            handshake.read_message(&wire[..n], &mut empty)?;
            let n = handshake.write_message(&[], &mut wire)?;
            write_frame(&mut stream, &wire[..n])?;
            let n = read_frame(&mut stream, &mut wire)?;
            handshake.read_message(&wire[..n], &mut empty)?;
            handshake
        };
        let peer = hex::encode(
            handshake
                .get_remote_static()
                .ok_or("missing peer identity")?,
        );
        Ok(Self {
            stream,
            cipher: handshake.into_transport_mode()?,
            peer,
            buffer: vec![0; MAX_FRAME],
            output: vec![0; MAX_FRAME],
        })
    }

    pub fn write(&mut self, data: &[u8]) -> Result<()> {
        let length = self.cipher.write_message(data, &mut self.buffer)?;
        write_frame(&mut self.stream, &self.buffer[..length])
    }

    pub fn read(&mut self) -> Result<&[u8]> {
        let length = read_frame(&mut self.stream, &mut self.buffer)?;
        let length = self
            .cipher
            .read_message(&self.buffer[..length], &mut self.output)?;
        Ok(&self.output[..length])
    }

    pub fn send(&mut self, packet: &Packet) -> Result<()> {
        self.write(&serde_json::to_vec(packet)?)
    }

    pub fn next_packet(&mut self) -> Result<Option<Packet>> {
        // EOF is clean only between packets, never inside a frame.
        if self.stream.peek(&mut [0])? == 0 {
            return Ok(None);
        }
        self.packet().map(Some)
    }

    pub fn packet(&mut self) -> Result<Packet> {
        Ok(serde_json::from_slice(self.read()?)?)
    }

    pub fn ack(&mut self) -> Result<()> {
        if matches!(self.packet()?, Packet::Ack) {
            Ok(())
        } else {
            Err("invalid acknowledgment".into())
        }
    }
}
