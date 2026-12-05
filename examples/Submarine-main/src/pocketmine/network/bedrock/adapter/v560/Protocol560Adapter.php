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

namespace pocketmine\network\bedrock\adapter\v560;

use Closure;
use pocketmine\network\bedrock\adapter\v560\palette\BlockPalette as BlockPalette560;
use pocketmine\network\bedrock\adapter\v560\palette\ItemPalette as ItemPalette560;
use pocketmine\network\bedrock\adapter\v560\protocol as v560;
use pocketmine\network\bedrock\adapter\v567\Protocol567Adapter;
use pocketmine\network\bedrock\palette\BlockPalette;
use pocketmine\network\bedrock\protocol\AvailableActorIdentifiersPacket;
use pocketmine\network\bedrock\protocol\DataPacket;
use pocketmine\network\bedrock\protocol\LevelEventPacket;
use pocketmine\network\bedrock\protocol\LevelSoundEventPacket;
use pocketmine\network\bedrock\protocol\UpdateBlockPacket;
use pocketmine\utils\Binary;
use function file_get_contents;
use function property_exists;

class Protocol560Adapter extends Protocol567Adapter{
	public const PROTOCOL_VERSION = 560;

	protected const PACKET_MAP = [
		v560\ProtocolInfo::ADD_ACTOR_PACKET => v560\AddActorPacket::class,
		v560\ProtocolInfo::ADD_ITEM_ACTOR_PACKET => v560\AddItemActorPacket::class,
		v560\ProtocolInfo::ADD_PLAYER_PACKET => v560\AddPlayerPacket::class,
		v560\ProtocolInfo::COMMAND_REQUEST_PACKET => v560\CommandRequestPacket::class,
		v560\ProtocolInfo::CRAFTING_DATA_PACKET => v560\CraftingDataPacket::class,
		v560\ProtocolInfo::CRAFTING_EVENT_PACKET => v560\CraftingEventPacket::class,
		v560\ProtocolInfo::CREATIVE_CONTENT_PACKET => v560\CreativeContentPacket::class,
		v560\ProtocolInfo::INVENTORY_CONTENT_PACKET => v560\InventoryContentPacket::class,
		v560\ProtocolInfo::INVENTORY_SLOT_PACKET => v560\InventorySlotPacket::class,
		v560\ProtocolInfo::INVENTORY_TRANSACTION_PACKET => v560\InventoryTransactionPacket::class,
		v560\ProtocolInfo::LOGIN_PACKET => v560\LoginPacket::class,
		v560\ProtocolInfo::MOB_ARMOR_EQUIPMENT_PACKET => v560\MobArmorEquipmentPacket::class,
		v560\ProtocolInfo::MOB_EQUIPMENT_PACKET => v560\MobEquipmentPacket::class,
		v560\ProtocolInfo::START_GAME_PACKET => v560\StartGamePacket::class,
	];

	/** @var string */
	protected $actorIdentifiers;

	public function __construct(){
		parent::__construct();

		BlockPalette560::lazyInit();
		ItemPalette560::lazyInit();

		$this->actorIdentifiers = file_get_contents(\pocketmine\PATH . "src/pocketmine/resources/bedrock/v560/actor_identifiers.nbt");
	}

	public function processClientToServer(string $buf) : ?DataPacket{
		$offset = 0;
		$pid = Binary::readUnsignedVarInt($buf, $offset);

		if(isset(self::PACKET_MAP[$pid])){
			$class = self::PACKET_MAP[$pid];

			return new $class($buf);
		}

		return parent::processClientToServer($buf);
	}

	public function processServerToClient(DataPacket $packet) : ?DataPacket{
		if($packet instanceof AvailableActorIdentifiersPacket){
			$pk = clone $packet;
			$pk->namedtag = $this->actorIdentifiers;
			return $pk;
		}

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

		return parent::processServerToClient($packet);
	}

	public function translateBlockId(int $runtimeId) : int{
		BlockPalette::getLegacyFromRuntimeId($runtimeId, $id, $meta);
		return BlockPalette560::getRuntimeFromLegacyId($id, $meta);
	}

	protected function processBlocks(DataPacket $packet, bool $clientToServer) : void{
		if($clientToServer){
			$c = function(int $runtimeId) : int{
				BlockPalette560::getLegacyFromRuntimeId($runtimeId, $id, $meta);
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
}