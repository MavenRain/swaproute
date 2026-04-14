module Api exposing
    ( closeQuoteWs
    , fetchPools
    , fetchTokens
    , openQuoteWs
    , requestQuote
    , serverMsgDecoder
    )

import Http
import Json.Decode as D
import Json.Encode as E
import Ports
import Types
    exposing
        ( ApiError(..)
        , CurveKind(..)
        , Hop
        , Pool
        , Quote
        , QuoteForm
        , QuoteStatus(..)
        , Route
        , RouteKind(..)
        , ServerMsg(..)
        , SplitLeg
        , SwapOutput
        , Token
        )


fetchTokens : String -> (Result ApiError (List Token) -> msg) -> Cmd msg
fetchTokens apiBase toMsg =
    Http.get
        { url = apiBase ++ "/tokens"
        , expect = expectJson toMsg (D.list tokenDecoder)
        }


fetchPools : String -> (Result ApiError (List Pool) -> msg) -> Cmd msg
fetchPools apiBase toMsg =
    Http.get
        { url = apiBase ++ "/pools"
        , expect = expectJson toMsg (D.list poolDecoder)
        }


requestQuote : String -> QuoteForm -> (Result ApiError Quote -> msg) -> Cmd msg
requestQuote apiBase form toMsg =
    Http.post
        { url = apiBase ++ "/quote"
        , body = Http.jsonBody (encodeQuoteForm form)
        , expect = expectJson toMsg quoteDecoder
        }



-- WebSocket -----------------------------------------------------------------


openQuoteWs : String -> QuoteForm -> Cmd msg
openQuoteWs apiBase form =
    Ports.openWs
        (E.object
            [ ( "url", E.string (wsUrl apiBase) )
            , ( "request", encodeWsRequest form )
            ]
        )


closeQuoteWs : Cmd msg
closeQuoteWs =
    Ports.closeWs ()


wsUrl : String -> String
wsUrl apiBase =
    if String.startsWith "https://" apiBase then
        "wss://" ++ String.dropLeft 8 apiBase ++ "/ws/quotes"

    else
        "ws://" ++ String.dropLeft 7 apiBase ++ "/ws/quotes"


encodeWsRequest : QuoteForm -> E.Value
encodeWsRequest form =
    E.object
        [ ( "token_in", E.string form.tokenIn )
        , ( "token_out", E.string form.tokenOut )
        , ( "amount_in", E.string form.amountIn )
        , ( "max_hops", E.int (String.toInt form.maxHops |> Maybe.withDefault 4) )
        , ( "tick_ms", E.int 500 )
        , ( "max_ticks", E.int 32 )
        ]


serverMsgDecoder : D.Decoder ServerMsg
serverMsgDecoder =
    D.field "type" D.string
        |> D.andThen
            (\tag ->
                case tag of
                    "frame" ->
                        D.map2 FrameMsg
                            (D.field "index" D.int)
                            (D.field "quote" quoteDecoder)

                    "error" ->
                        D.map ErrorMsg (D.field "message" D.string)

                    "done" ->
                        D.succeed DoneMsg

                    other ->
                        D.fail ("unknown server msg: " ++ other)
            )



-- Encoders ------------------------------------------------------------------


encodeQuoteForm : QuoteForm -> E.Value
encodeQuoteForm form =
    E.object
        [ ( "token_in", E.string form.tokenIn )
        , ( "token_out", E.string form.tokenOut )
        , ( "amount_in", E.string form.amountIn )
        , ( "max_hops", E.int (String.toInt form.maxHops |> Maybe.withDefault 4) )
        ]



-- Decoders ------------------------------------------------------------------


tokenDecoder : D.Decoder Token
tokenDecoder =
    D.map2 Token
        (D.field "id" D.string)
        (D.field "label" D.string)


poolDecoder : D.Decoder Pool
poolDecoder =
    D.map6 Pool
        (D.field "id" D.int)
        (D.field "token_a" D.string)
        (D.field "token_b" D.string)
        (D.field "reserve_a" D.string)
        (D.field "reserve_b" D.string)
        (D.field "curve" curveKindDecoder)


curveKindDecoder : D.Decoder CurveKind
curveKindDecoder =
    D.field "kind" D.string
        |> D.andThen
            (\kind ->
                case kind of
                    "constant_product" ->
                        D.map (\fee -> ConstantProduct { feeBps = fee })
                            (D.field "fee_bps" D.int)

                    "stable_swap" ->
                        D.map2
                            (\amp fee -> StableSwap { amplification = amp, feeBps = fee })
                            (D.field "amplification" D.int)
                            (D.field "fee_bps" D.int)

                    other ->
                        D.fail ("unknown curve kind: " ++ other)
            )


hopDecoder : D.Decoder Hop
hopDecoder =
    D.map3 Hop
        (D.field "pool_id" D.int)
        (D.field "token_in" D.string)
        (D.field "token_out" D.string)


routeDecoder : D.Decoder Route
routeDecoder =
    D.map Route (D.field "hops" (D.list hopDecoder))


splitLegDecoder : D.Decoder SplitLeg
splitLegDecoder =
    D.map2 SplitLeg
        (D.field "weight_bps" D.int)
        (D.field "route" routeDecoder)


routeKindDecoder : D.Decoder RouteKind
routeKindDecoder =
    D.field "kind" D.string
        |> D.andThen
            (\kind ->
                case kind of
                    "single" ->
                        D.map SingleRoute (D.field "route" routeDecoder)

                    "split" ->
                        D.map SplitRoute (D.field "legs" (D.list splitLegDecoder))

                    other ->
                        D.fail ("unknown route kind: " ++ other)
            )


quoteStatusDecoder : D.Decoder QuoteStatus
quoteStatusDecoder =
    D.oneOf
        [ D.string
            |> D.andThen
                (\s ->
                    case s of
                        "fresh" ->
                            D.succeed Fresh

                        "expired" ->
                            D.succeed Expired

                        other ->
                            D.fail ("unknown status: " ++ other)
                )
        , D.field "stale" (D.field "last_valid_secs" D.int)
            |> D.map Stale
        ]


swapOutputDecoder : D.Decoder SwapOutput
swapOutputDecoder =
    D.map2 SwapOutput
        (D.field "amount_out" D.string)
        (D.field "price_impact_bps" D.int)


quoteDecoder : D.Decoder Quote
quoteDecoder =
    D.map6 Quote
        (D.field "token_in" D.string)
        (D.field "token_out" D.string)
        (D.field "swap" swapOutputDecoder)
        (D.field "route" routeKindDecoder)
        (D.field "gas_estimate" D.int)
        (D.field "status" quoteStatusDecoder)



-- HTTP error mapping --------------------------------------------------------


expectJson : (Result ApiError a -> msg) -> D.Decoder a -> Http.Expect msg
expectJson toMsg decoder =
    Http.expectStringResponse toMsg <|
        \response ->
            case response of
                Http.BadUrl_ url ->
                    Err (BadUrl url)

                Http.Timeout_ ->
                    Err Timeout

                Http.NetworkError_ ->
                    Err NetworkDown

                Http.BadStatus_ metadata body ->
                    Err (BadStatus metadata.statusCode (extractErrorMessage body))

                Http.GoodStatus_ _ body ->
                    D.decodeString decoder body
                        |> Result.mapError (\err -> BadBody (D.errorToString err))


extractErrorMessage : String -> String
extractErrorMessage body =
    D.decodeString (D.field "message" D.string) body
        |> Result.withDefault body
