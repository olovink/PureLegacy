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

namespace pocketmine\network\bedrock\adapter\v554;

use pocketmine\network\bedrock\adapter\v554\protocol\AddActorPacket as AddActorPacket554;
use pocketmine\network\bedrock\adapter\v554\protocol\AddPlayerPacket as AddPlayerPacket554;
use pocketmine\network\bedrock\adapter\v554\protocol\LoginPacket as LoginPacket554;
use pocketmine\network\bedrock\adapter\v554\protocol\ProtocolInfo as ProtocolInfo554;
use pocketmine\network\bedrock\adapter\v554\protocol\SetActorDataPacket as SetActorDataPacket554;
use pocketmine\network\bedrock\adapter\v557\Protocol557Adapter;
use pocketmine\network\bedrock\protocol\BiomeDefinitionListPacket;
use pocketmine\network\bedrock\protocol\DataPacket;
use pocketmine\network\bedrock\protocol\PacketPool;
use pocketmine\utils\Binary;
use function file_get_contents;
use function property_exists;

class Protocol554Adapter extends Protocol557Adapter{
	public const PROTOCOL_VERSION = 554;

	protected const PACKET_MAP = [
		ProtocolInfo554::ADD_ACTOR_PACKET => AddActorPacket554::class,
		ProtocolInfo554::ADD_PLAYER_PACKET => AddPlayerPacket554::class,
		ProtocolInfo554::SET_ACTOR_DATA_PACKET => SetActorDataPacket554::class,
		ProtocolInfo554::LOGIN_PACKET => LoginPacket554::class,
	];

	/** @var string */
	protected $biomeDefinitions;

	public function __construct(){
		parent::__construct();

		$this->biomeDefinitions = file_get_contents(\pocketmine\PATH . "src/pocketmine/resources/bedrock/v554/biome_definitions.nbt");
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
		if($packet instanceof BiomeDefinitionListPacket){
			$pk = clone $packet;
			$pk->namedtag = $this->biomeDefinitions;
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

	public function getProtocolVersion() : int{
		return self::PROTOCOL_VERSION;
	}
}