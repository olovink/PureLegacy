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

namespace pocketmine\network\bedrock\adapter\v545;

use pocketmine\network\bedrock\adapter\v545\protocol\CraftingDataPacket as CraftingDataPacket545;
use pocketmine\network\bedrock\adapter\v545\protocol\ItemStackRequestPacket as ItemStackRequestPacket545;
use pocketmine\network\bedrock\adapter\v545\protocol\LoginPacket as LoginPacket545;
use pocketmine\network\bedrock\adapter\v545\protocol\NetworkSettingsPacket as NetworkSettingsPacket545;
use pocketmine\network\bedrock\adapter\v545\protocol\ProtocolInfo as ProtocolInfo545;
use pocketmine\network\bedrock\adapter\v554\Protocol554Adapter;
use pocketmine\network\bedrock\protocol\BiomeDefinitionListPacket;
use pocketmine\network\bedrock\protocol\CraftingDataPacket;
use pocketmine\network\bedrock\protocol\DataPacket;
use pocketmine\network\bedrock\protocol\NetworkSettingsPacket;
use pocketmine\utils\Binary;
use function file_get_contents;

class Protocol545Adapter extends Protocol554Adapter{
	public const PROTOCOL_VERSION = 545;
	public const RAKNET_PROTOCOL_VERSION = 10;

	/** @var string */
	protected $biomeDefinitions;

	public function __construct(){
		parent::__construct();

		$this->biomeDefinitions = file_get_contents(\pocketmine\PATH . "src/pocketmine/resources/bedrock/v545/biome_definitions.nbt");
	}

	public function processClientToServer(string $buf) : ?DataPacket{
		$offset = 0;
		$pid = Binary::readUnsignedVarInt($buf, $offset);

		if($pid === ProtocolInfo545::LOGIN_PACKET){
			return new LoginPacket545($buf);
		}

		if($pid === ProtocolInfo545::ITEM_STACK_REQUEST_PACKET){
			return new ItemStackRequestPacket545($buf);
		}

		return parent::processClientToServer($buf);
	}

	public function processServerToClient(DataPacket $packet) : ?DataPacket{
		if($packet instanceof BiomeDefinitionListPacket){
			$pk = clone $packet;
			$pk->namedtag = $this->biomeDefinitions;
			return $pk;
		}

		if($packet instanceof CraftingDataPacket){
			$pk = new CraftingDataPacket545();
			$pk->entries = $packet->entries;
			$pk->potionTypeRecipes = $packet->potionTypeRecipes;
			$pk->potionContainerRecipes = $packet->potionContainerRecipes;
			$pk->materialReducerRecipes = $packet->materialReducerRecipes;
			$pk->cleanRecipes = $packet->cleanRecipes;
			return $pk;
		}

		if($packet instanceof NetworkSettingsPacket){
			$pk = new NetworkSettingsPacket545();
			$pk->compressionThreshold = $packet->compressionThreshold;
			return $pk;
		}

		return parent::processServerToClient($packet);
	}

	public function getProtocolVersion() : int{
		return self::PROTOCOL_VERSION;
	}

	public function getRakNetProtocolVersion() : int{
		return self::RAKNET_PROTOCOL_VERSION;
	}
}