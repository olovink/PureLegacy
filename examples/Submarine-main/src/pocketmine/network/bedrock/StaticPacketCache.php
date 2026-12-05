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

namespace pocketmine\network\bedrock;

use pocketmine\Server;
use pocketmine\network\bedrock\adapter\ProtocolAdapterFactory;
use pocketmine\network\bedrock\palette\ActorMapping;
use pocketmine\network\bedrock\protocol\AvailableActorIdentifiersPacket;
use pocketmine\network\bedrock\protocol\BiomeDefinitionListPacket;
use pocketmine\network\bedrock\protocol\ProtocolInfo;
use function file_get_contents;

final class StaticPacketCache{
	/** @var string[] */
	private static $biomeDefs = [];
	/** @var string[] */
	private static $availableActorIdentifiers = [];
	/** @var BiomeDefinitionListPacket */
	private static BiomeDefinitionListPacket $biomeDefsPkt;
	/** @var AvailableActorIdentifiersPacket */
	private static AvailableActorIdentifiersPacket $actorIdentifiersPkt;

	public static function init() : void{
		$biomeDefs = new BiomeDefinitionListPacket();
		$biomeDefs->namedtag = file_get_contents(\pocketmine\PATH . "src/pocketmine/resources/bedrock/biome_definitions.nbt");
		self::$biomeDefsPkt = clone $biomeDefs;

		$actorIdentifiers = new AvailableActorIdentifiersPacket();
		$actorIdentifiers->namedtag = ActorMapping::getEncodedActorIdentifiers();
		self::$actorIdentifiersPkt = clone $actorIdentifiers;

		$protocols = [ProtocolInfo::CURRENT_PROTOCOL];
		if (!Server::getInstance()->getAdvancedProperty("server.fast-boot", false)) {
			foreach(array_keys(ProtocolAdapterFactory::PROTOCOL_ADAPTERS) as $protocol){
				$protocols[] = $protocol;
			}
		}

		foreach($protocols as $protocol){
			self::initProtocol($protocol);
		}
	}

	public static function initProtocol(int $protocol) : string{
		$adapter = ProtocolAdapterFactory::get($protocol);

		$stream = new BedrockPacketBatch();
		if($adapter === null){
			$stream->putPacket(self::$biomeDefsPkt);
		}else{
			$stream->putPacket($adapter->processServerToClient(self::$biomeDefsPkt));
		}

		self::$biomeDefs[$protocol] = NetworkCompression::compress($stream->buffer);

		$stream->reset();
		if($adapter === null){
			$stream->putPacket(self::$actorIdentifiersPkt);
		}else{
			$stream->putPacket($adapter->processServerToClient(self::$actorIdentifiersPkt));
		}

		return self::$availableActorIdentifiers[$protocol] = NetworkCompression::compress($stream->buffer);
	}

	/**
	 * @param int $protocol
	 *
	 * @return string
	 */
	public static function getBiomeDefs(int $protocol) : string{
		return self::$biomeDefs[$protocol];
	}

	/**
	 * @param int $protocol
	 *
	 * @return string
	 */
	public static function getAvailableActorIdentifiers(int $protocol) : string{
		$actorIdentifiers = self::$availableActorIdentifiers[$protocol] ?? null;
		if ($actorIdentifiers === NULL && isset(ProtocolAdapterFactory::PROTOCOL_ADAPTERS[$protocol])) {
			$actorIdentifiers = self::initProtocol($protocol);
		}
		return $actorIdentifiers;
	}
}