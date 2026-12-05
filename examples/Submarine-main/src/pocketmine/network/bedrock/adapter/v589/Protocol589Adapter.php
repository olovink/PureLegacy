<?php

/*
 *
 *                            __  __ _
 *     /\                    |  \/  (_)
 *    /  \   __ _ _   _  __ _| \  / |_ _ __   ___
 *   / /\ \ / _` | | | |/ _` | |\/| | | '_ \ / _ \
 *  / ____ \ (_| | |_| | (_| | |  | | | | | |  __/
 * /_/    \_\__, |\__,_|\__,_|_|  |_|_|_| |_|\___|
 *             | |
 *             |_|
 *
 * This program is private software. No license required.
 * Publication of this program is forbidden and will be punished.
 *
 * @author GreenWix Project
 * @link https://www.greenwix.fun
 *
 *
*/

declare(strict_types=1);

namespace pocketmine\network\bedrock\adapter\v589;

use Closure;
use pocketmine\network\bedrock\adapter\v594\Protocol594Adapter;
use pocketmine\network\bedrock\adapter\v589\palette\BlockPalette as BlockPalette589;
use pocketmine\network\bedrock\adapter\v589\palette\ItemPalette as ItemPalette589;
use pocketmine\network\bedrock\adapter\v589\protocol as v589;
use pocketmine\network\bedrock\palette\BlockPalette;
use pocketmine\network\bedrock\protocol\DataPacket;
use pocketmine\network\bedrock\protocol\LevelEventPacket;
use pocketmine\network\bedrock\protocol\LevelSoundEventPacket;
use pocketmine\network\bedrock\protocol\PacketPool;
use pocketmine\network\bedrock\protocol\UpdateBlockPacket;
use pocketmine\network\mcpe\RakLibInterface;
use pocketmine\utils\Binary;
use function property_exists;

class Protocol589Adapter extends Protocol594Adapter{
	public const PROTOCOL_VERSION = 589;

	protected const PACKET_MAP = [
		v589\ProtocolInfo::LOGIN_PACKET => v589\LoginPacket::class,
		v589\ProtocolInfo::AVAILABLE_COMMANDS_PACKET => v589\AvailableCommandsPacket::class,
		v589\ProtocolInfo::RESOURCE_PACKS_INFO_PACKET => v589\ResourcePacksInfoPacket::class,
		v589\ProtocolInfo::DISCONNECT_PACKET => v589\DisconnectPacket::class,
	];

	public function __construct(){
		BlockPalette589::lazyInit();
		ItemPalette589::lazyInit();
	}

	public function processClientToServer(string $buf) : ?DataPacket{
		$offset = 0;
		$pid = Binary::readUnsignedVarInt($buf, $offset);

		if(isset(self::PACKET_MAP[$pid])){
			$class = self::PACKET_MAP[$pid];

			return new $class($buf);
		}

		$packet = PacketPool::getPacket($buf);
		$this->processBlocks($packet, true);
		return $packet;
	}

	public function processServerToClient(DataPacket $packet) : ?DataPacket{
		$pid = $packet->pid();
		if(isset(self::PACKET_MAP[$pid])){
			$class = self::PACKET_MAP[$pid];

			$pk = new $class();
			foreach($packet as $k => $v){
				if($k === "isEncoded" or $k === "wasDecoded" or $k === "buffer" or $k === "offset"){
					continue;
				}

				if(property_exists($pk, $k)){
					$pk->{$k} = $v;
				}
			}

			return $pk;
		}

		$packet = clone $packet;
		$this->processBlocks($packet, false);

		$packet->isEncoded = false;
		return $packet;
	}

	public function translateBlockId(int $runtimeId) : int{
		BlockPalette::getLegacyFromRuntimeId($runtimeId, $id, $meta);
		return BlockPalette589::getRuntimeFromLegacyId($id, $meta);
	}

	protected function processBlocks(DataPacket $packet, bool $clientToServer) : void{
		if($clientToServer){
			$c = function(int $runtimeId) : int{
				BlockPalette589::getLegacyFromRuntimeId($runtimeId, $id, $meta);
				return BlockPalette::getRuntimeFromLegacyId($id, $meta);
			};

			if(!$packet->wasDecoded){
				$packet->decode();
			}
		}else{
			$c = Closure::fromCallable([$this, 'translateBlockId']);
		}

		if($packet instanceof LevelSoundEventPacket){
			if($packet->sound === LevelSoundEventPacket::SOUND_HIT or $packet->sound === LevelSoundEventPacket::SOUND_PLACE){
				$packet->extraData = $c($packet->extraData);
			}
		}elseif($packet instanceof UpdateBlockPacket){
			$packet->blockRuntimeId = $c($packet->blockRuntimeId);
		}elseif($packet instanceof LevelEventPacket){
			if($packet->evid === LevelEventPacket::EVENT_PARTICLE_PUNCH_BLOCK){
				$face = $packet->data >> 24;
				$packet->data = $c($packet->data & 0xffffff) | ($face << 24);
			}elseif($packet->evid === LevelEventPacket::EVENT_PARTICLE_DESTROY){
				$packet->data = $c($packet->data);
			}
		}
	}

	public function getChunkProtocol() : int{
		return self::PROTOCOL_VERSION;
	}

	public function getProtocolVersion() : int{
		return self::PROTOCOL_VERSION;
	}

	public function getRakNetProtocolVersion() : int{
		return RakLibInterface::BEDROCK_RAKNET_PROTOCOL_VERSION;
	}
}